//! message-padding: application ciphertext padded to buckets, blobs padded to
//! buckets behind the `0xF0A7` capability, and the receiver's checks.

use client::messaging::MAX_CONTENT_BYTES;
use client::mls::group::join_config_padded;
use client::store::Store;
use openmls::prelude::MlsGroup;
use openmls_basic_credential::SignatureKeyPair;
use openmls_traits::OpenMlsProvider as _;
use protocol::message_padding::{APPLICATION_BUCKETS, application_bucket, varint_len};
use protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES;

use crate::support::mls;
use crate::support::{Check, open_store, temp_dir};
use client::keystore::MemoryKeyStore;

struct Pair {
    _dirs: (tempfile::TempDir, tempfile::TempDir),
    alice: (Store, MlsGroup, SignatureKeyPair),
    bob: (Store, MlsGroup, SignatureKeyPair),
}

/// Alice creates a group and adds Bob; Bob's stored config has no padding,
/// like an app from before this change.
fn pair() -> Pair {
    let (dir_a, dir_b) = (temp_dir(), temp_dir());
    let (keys_a, keys_b) = (MemoryKeyStore::new(), MemoryKeyStore::new());
    let store_a = open_store(dir_a.path(), &keys_a);
    let store_b = open_store(dir_b.path(), &keys_b);
    let (signer_a, signer_b) = (mls::signer(), mls::signer());
    let kp = mls::key_package(&store_b, "bob", &signer_b);
    let (group_a, welcome) = mls::create_and_add(&store_a, &signer_a, kp);
    let group_b = mls::join(&store_b, &welcome);
    assert_eq!(group_b.configuration().padding_size(), 0);
    Pair {
        _dirs: (dir_a, dir_b),
        alice: (store_a, group_a, signer_a),
        bob: (store_b, group_b, signer_b),
    }
}

/// Encrypts `content` padded to its bucket, as the outbox does.
fn send_padded(
    store: &Store,
    group: &mut MlsGroup,
    signer: &SignatureKeyPair,
    content: &[u8],
) -> Vec<u8> {
    let bucket = application_bucket(content.len()).check("a bucket");
    group
        .set_configuration(store.mls().storage(), &join_config_padded(bucket))
        .check("set padding");
    mls::send(store, group, signer, content)
}

/// The bytes of the envelope around the encrypted content.
fn header(envelope: usize, bucket: usize) -> usize {
    envelope - bucket - varint_len(bucket)
}

// spec: message-padding/application-messages-are-padded-to-buckets
// spec: message-padding/padded-sizes-stay-within-the-server-s-limits
#[test]
fn every_content_length_encrypts_to_exactly_its_bucket() {
    let Pair { alice, bob, _dirs } = pair();
    let (store_a, mut group_a, signer_a) = alice;
    let (store_b, mut group_b, _) = bob;
    let mut lengths = vec![0, 1, 63, 64, 100];
    for bucket in APPLICATION_BUCKETS {
        let largest = (0..=MAX_CONTENT_BYTES)
            .rev()
            .find(|len| application_bucket(*len) == Some(bucket));
        if let Some(largest) = largest {
            lengths.extend([largest.saturating_sub(1), largest, largest + 1]);
        }
    }
    lengths.push(MAX_CONTENT_BYTES);
    lengths.retain(|len| *len <= MAX_CONTENT_BYTES);
    lengths.sort_unstable();
    lengths.dedup();

    let mut fixed_header = None;
    for len in lengths {
        let content = vec![0x5a; len];
        let bucket = application_bucket(len).check("a bucket");
        let wire = send_padded(&store_a, &mut group_a, &signer_a, &content);
        let around = header(wire.len(), bucket);
        assert_eq!(
            *fixed_header.get_or_insert(around),
            around,
            "content of {len}"
        );
        assert!(
            wire.len() <= MAX_APPLICATION_CIPHERTEXT_BYTES,
            "content of {len}"
        );
        let got = mls::receive(&store_b, &mut group_b, &wire).check("Bob decrypts");
        assert_eq!(got, Some(content), "content of {len}");
    }
}

// spec: message-padding/padded-and-unpadded-messages-both-decrypt
#[test]
fn padded_and_unpadded_messages_both_decrypt_after_reload() {
    let Pair { alice, bob, _dirs } = pair();
    let (store_a, group_a, signer_a) = alice;
    let (store_b, group_b, signer_b) = bob;
    let group_id = group_a.group_id().clone();
    drop((group_a, group_b));
    let mut group_a = mls::load(&store_a, &group_id);
    let mut group_b = mls::load(&store_b, &group_id);

    // Alice pads; Bob, with no padding configured, reads it.
    let padded = send_padded(&store_a, &mut group_a, &signer_a, b"on my way");
    let got = mls::receive(&store_b, &mut group_b, &padded).check("Bob decrypts");
    assert_eq!(got.as_deref(), Some(&b"on my way"[..]));

    // Bob sends unpadded; Alice, padding, reads it.
    let unpadded = mls::send(&store_b, &mut group_b, &signer_b, b"ok");
    assert!(unpadded.len() < padded.len());
    let got = mls::receive(&store_a, &mut group_a, &unpadded).check("Alice decrypts");
    assert_eq!(got.as_deref(), Some(&b"ok"[..]));

    // The padding Alice set is stored with the group.
    let reloaded = mls::load(&store_a, &group_id);
    assert_eq!(reloaded.configuration().padding_size(), 256);
}

/// The bucket of a move on a `rows`×`cols` board with `players` players,
/// after `drawn` of its edges are claimed.
fn move_bucket(rows: u32, cols: u32, players: usize, drawn: usize) -> usize {
    use client::UserId;
    use client::games::content::{DecodedGameEvent, GameAction};
    use client::games::engine::{BoardView, Edge};
    let roster: Vec<UserId> = (0..players)
        .map(|i| UserId::new(format!("player{i}"), "chat.example"))
        .collect();
    let mut edges = Vec::new();
    for row in 0..=rows {
        for col in 0..cols {
            edges.push(Edge::horizontal(row, col));
        }
    }
    for row in 0..rows {
        for col in 0..=cols {
            edges.push(Edge::vertical(row, col));
        }
    }
    let all = edges.len();
    edges.truncate(drawn.min(all));
    let finished = drawn >= all;
    let boxes = if finished {
        (0..rows)
            .flat_map(|r| (0..cols).map(move |c| (r, c)))
            .enumerate()
            .map(|(i, (r, c))| (r, c, roster[i % players].clone()))
            .collect()
    } else {
        Vec::new()
    };
    let turn = (!finished).then(|| roster[drawn % players].clone());
    let event = DecodedGameEvent {
        game_id: [7; 16],
        action: GameAction::Move {
            move_number: u32::try_from(drawn).check("move number"),
            edge: Edge::horizontal(0, 0),
            snapshot: Some(BoardView {
                box_rows: rows,
                box_cols: cols,
                players: roster.clone(),
                drawn: edges,
                boxes,
                resigned: Vec::new(),
                player_on_turn: turn,
                finished,
            }),
        },
    };
    let content =
        client::messaging::encode_game(&event, std::time::SystemTime::now()).check("encode");
    application_bucket(content.len()).check("a bucket")
}

// spec: message-padding/application-messages-are-padded-to-buckets
#[test]
fn a_game_s_moves_stay_in_one_bucket_and_small_ones_look_like_short_texts() {
    let text =
        client::messaging::encode_text("on my way", std::time::SystemTime::now()).check("encode");
    assert_eq!(application_bucket(text.len()), Some(256));
    for (rows, cols, players, bucket) in [
        (3, 3, 2, 256),
        (5, 5, 4, 512),
        (10, 10, 8, 512),
        (25, 25, 8, 2048),
    ] {
        let edges = (rows as usize + 1) * cols as usize + rows as usize * (cols as usize + 1);
        for drawn in [0, 1, edges / 2, edges - 1] {
            assert_eq!(
                move_bucket(rows, cols, players, drawn),
                bucket,
                "{rows}×{cols}, {players} players, {drawn} drawn"
            );
        }
    }
}

// spec: message-padding/blobs-are-padded-to-size-buckets
// spec: message-padding/padded-blobs-are-stripped-and-checked
#[test]
fn a_padded_blob_is_byte_identical_on_retry_and_strips_to_its_media() {
    use client::media::crypto::{CryptoError, decrypt_media, encrypt, encrypt_to, fresh};
    let (id, key) = fresh().check("fresh");
    let media = vec![0x42; 30_000];
    let first = encrypt_to(&key, &id, &media, 65_536).check("pad");
    let retry = encrypt_to(&key, &id, &media, 65_536).check("pad again");
    assert_eq!(first.len(), 65_536);
    assert_eq!(first, retry);
    assert_eq!(
        decrypt_media(&key, &id, &first, 30_000).check("strip"),
        media
    );

    // An unpadded blob from an old app is used whole.
    let old = encrypt(&key, &id, &media).check("unpadded");
    assert_eq!(old.len(), 30_040);
    assert_eq!(decrypt_media(&key, &id, &old, 0).check("whole"), media);

    // A non-zero byte after the media does not decrypt.
    let mut tail = media.clone();
    tail.extend_from_slice(&[0, 0, 1, 0]);
    let forged = encrypt(&key, &id, &tail).check("forged");
    assert_eq!(
        decrypt_media(&key, &id, &forged, 30_000),
        Err(CryptoError::Invalid)
    );
}

/// Commits an own-leaf update the way the engine's rotation does, and merges
/// it; returns the commit.
fn rotate(store: &Store, group: &mut MlsGroup, signer: &SignatureKeyPair) -> Vec<u8> {
    let staged = client::membership::stage(
        group,
        store.mls(),
        signer,
        client::membership::CommitPlan {
            force_path: true,
            ..Default::default()
        },
    )
    .check("stage the rotation");
    group.merge_pending_commit(store.mls()).check("merge");
    staged.commit
}

// spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities
// spec: message-padding/blob-padding-waits-for-every-member-s-app
#[test]
fn own_leaf_updates_list_the_marker_and_open_the_blob_gate() {
    use client::mls::group::{every_leaf_pads, own_leaf_pads};
    let Pair { alice, bob, _dirs } = pair();
    let (store_a, mut group_a, signer_a) = alice;
    let (store_b, mut group_b, signer_b) = bob;
    // Both leaves come from KeyPackages of an app from before this change.
    assert!(!own_leaf_pads(&group_a) && !own_leaf_pads(&group_b));
    assert!(!every_leaf_pads(&group_a));

    // Alice's update lists the marker; Bob's leaf still keeps the gate shut.
    let commit = rotate(&store_a, &mut group_a, &signer_a);
    mls::receive(&store_b, &mut group_b, &commit).check("Bob merges");
    assert!(own_leaf_pads(&group_a));
    assert!(!every_leaf_pads(&group_a) && !every_leaf_pads(&group_b));

    // Bob updates too: the gate opens for both.
    let commit = rotate(&store_b, &mut group_b, &signer_b);
    mls::receive(&store_a, &mut group_a, &commit).check("Alice merges");
    assert!(every_leaf_pads(&group_a) && every_leaf_pads(&group_b));
}

mod full_path {
    use crate::support::Check;
    use crate::support::device::{self, Device, member};
    use crate::support::server::TestServer;
    use client::{Event, MessageBody, MessageId, SendStatus};
    use protocol::message_padding::APPLICATION_TOP_BUCKET;

    async fn chat(server: &TestServer) -> (Device, Device, Device) {
        let admin = device::admin_with_group(server).await;
        let alice = device::member_of_group(&admin, "alice").await;
        let bob = device::member_of_group(&admin, "bob").await;
        let everyone = [member(&admin), member(&alice), member(&bob)];
        for device in [&admin, &alice, &bob] {
            device.wait_members(&everyone).await;
        }
        (admin, alice, bob)
    }

    async fn wait_accepted(device: &mut Device, id: MessageId) {
        device
            .wait_event(
                "the message accepted",
                |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
            )
            .await;
    }

    async fn go_offline(server: &TestServer, device: &Device) {
        device.client.stop();
        server.wait_offline_recorded(&device.device_id()).await;
    }

    /// The stored `APPLICATION` envelope sizes, oldest first.
    async fn application_sizes(server: &TestServer) -> Vec<usize> {
        server
            .query(|db| {
                let mut statement = db.prepare(
                    "SELECT length(ciphertext) FROM envelopes WHERE kind = 1 ORDER BY server_seq",
                )?;
                let sizes = statement
                    .query_map([], |row| row.get::<_, i64>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(sizes.into_iter().map(|size| size as usize).collect())
            })
            .await
    }

    /// A recorder's WAV: `ms` of a swelling tone, mono, 48 kHz, 16 bit.
    fn recording(ms: u64) -> Vec<u8> {
        let rate = 48_000u32;
        let mut data = Vec::new();
        for i in 0..ms * u64::from(rate) / 1000 {
            let t = i as f32 / rate as f32;
            let swell = (0.5 + 0.5 * (2.0 * std::f32::consts::PI * 1.2 * t).sin()).powi(2);
            let tone = (2.0 * std::f32::consts::PI * 160.0 * t).sin();
            data.extend_from_slice(&((0.5 * swell * tone * 32767.0) as i16).to_le_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        for field in [1u16, 1] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    fn mp4(len: usize) -> Vec<u8> {
        let mut out = vec![0, 0, 0, 0x18];
        out.extend_from_slice(b"ftyp");
        out.extend_from_slice(b"isomiso2avc1mp41");
        out.resize(len, 0xAB);
        out
    }

    fn blob_sizes(server: &TestServer) -> Vec<u64> {
        server
            .blobs()
            .iter()
            .map(|name| {
                std::fs::metadata(server.blob_dir().join(name))
                    .check("blob file")
                    .len()
            })
            .collect()
    }

    // spec: message-padding/application-messages-are-padded-to-buckets
    // spec: message-padding/padded-sizes-stay-within-the-server-s-limits
    #[tokio::test(flavor = "multi_thread")]
    async fn texts_and_the_largest_text_go_out_padded_to_their_buckets() {
        let server = TestServer::start().await;
        let (_admin, mut alice, mut bob) = chat(&server).await;
        go_offline(&server, &bob).await;
        let longest = "a".repeat(client::messaging::MAX_CONTENT_BYTES - 20);
        for text in [
            "on my way".to_owned(),
            "x".repeat(200),
            "y".repeat(380),
            longest.clone(),
        ] {
            let id = alice.client.send_text(&text).check("send");
            wait_accepted(&mut alice, id).await;
        }
        let sizes = application_sizes(&server).await;
        let [short, two_hundred, three_eighty, top] = sizes[..] else {
            panic!("four envelopes, got {sizes:?}");
        };
        // The same header around each bucket: the bucket shows, not the text.
        assert_eq!(two_hundred, three_eighty);
        assert_eq!(two_hundred - short, 256);
        assert!(top > APPLICATION_TOP_BUCKET && top <= 65_536, "{top}");

        bob.client.start().await.check("start bob");
        bob.wait_event(
            "the longest text",
            |e| matches!(e, Event::Message(m) if m.body == MessageBody::Text(longest.clone())),
        )
        .await;
    }

    // spec: message-padding/blobs-are-padded-to-size-buckets
    // spec: message-padding/padded-blobs-are-stripped-and-checked
    #[tokio::test(flavor = "multi_thread")]
    async fn voice_messages_of_different_lengths_upload_the_same_size() {
        let server = TestServer::start().await;
        let (_admin, mut alice, mut bob) = chat(&server).await;
        for ms in [5_000, 15_000] {
            let id = alice
                .client
                .send_audio(&recording(ms), None)
                .await
                .check("send_audio");
            wait_accepted(&mut alice, id).await;
        }
        assert_eq!(blob_sizes(&server), [65_536, 65_536]);

        // Bob opens the second: exactly the clip, cached without padding.
        let mut received = Vec::new();
        while received.len() < 2 {
            if let Event::Message(m) = bob
                .wait_event(
                    "a voice message",
                    |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Audio(_))),
                )
                .await
            {
                received.push(m.id);
            }
        }
        let path = bob
            .client
            .download_audio(received[1])
            .await
            .check("download");
        let clip = std::fs::read(path).check("clip");
        assert!(clip.len() < 65_536 - 40);
        assert!(clip.starts_with(b"OggS"));
        assert_ne!(clip.last(), Some(&0), "no padding kept");
    }

    // spec: message-padding/padded-sizes-stay-within-the-server-s-limits
    // spec: message-padding/padded-blobs-are-stripped-and-checked
    #[tokio::test(flavor = "multi_thread")]
    async fn a_video_above_the_last_bucket_pads_to_the_cap_and_is_accepted() {
        let cap = 5_000_000u64;
        let server = TestServer::start_with_video_cap(cap).await;
        let (_admin, mut alice, mut bob) = chat(&server).await;
        let clip = mp4(4_500_000);
        let frame: Vec<u8> = (0..16 * 16).flat_map(|i| [i as u8, 0, 128, 255]).collect();
        let id = alice
            .client
            .send_video(&clip, 3_000, 640, 360, &frame, 16, 16, None, &[])
            .await
            .check("send_video");
        wait_accepted(&mut alice, id).await;
        assert_eq!(blob_sizes(&server), [cap]);

        let received = bob
            .wait_event(
                "a video",
                |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Video(_))),
            )
            .await;
        let Event::Message(received) = received else {
            unreachable!()
        };
        let path = bob
            .client
            .download_video(received.id)
            .await
            .check("download");
        assert_eq!(std::fs::read(path).check("clip"), clip);
    }
}
