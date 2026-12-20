//! push-notifier: The caller's socket decides what it may send; Rate ceilings per
//! token and per role; the sealed payload's sizes.

use notifier::Role;
use notifier::pb::{RejectReason, SendOutcome};
use push::Delivery;

use crate::support::{FakeDeliver, core, outcome, sealed, sealed_sized, send, wake};

// spec: push-notifier/the-caller-s-socket-decides-what-it-may-send
#[tokio::test]
async fn each_socket_sends_only_its_own_kind() {
    let fake = FakeDeliver::new(Delivery::Sent);
    let core = core(fake.clone());
    assert_eq!(
        outcome(&send(&core, Role::Game, wake(1)).await),
        (SendOutcome::Rejected, RejectReason::Role)
    );
    assert_eq!(
        outcome(&send(&core, Role::Chat, sealed()).await),
        (SendOutcome::Rejected, RejectReason::Role)
    );
    assert!(fake.calls().is_empty(), "nothing went to Apple or Google");

    assert_eq!(
        send(&core, Role::Chat, wake(2)).await.outcome(),
        SendOutcome::Sent
    );
    assert_eq!(
        send(&core, Role::Game, sealed()).await.outcome(),
        SendOutcome::Sent
    );
    assert_eq!(fake.calls().len(), 2);
}

// spec: push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list
#[tokio::test]
async fn a_wrong_sized_sealed_payload_is_refused_and_not_sent() {
    let fake = FakeDeliver::new(Delivery::Sent);
    let core = core(fake.clone());
    use protocol::push_notifier::{SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES};
    for request in [
        sealed_sized(SEALED_PUSH_KID_BYTES, SEALED_PUSH_CIPHERTEXT_BYTES - 1),
        sealed_sized(SEALED_PUSH_KID_BYTES + 1, SEALED_PUSH_CIPHERTEXT_BYTES),
    ] {
        assert_eq!(
            outcome(&send(&core, Role::Game, request).await),
            (SendOutcome::Rejected, RejectReason::Payload)
        );
    }
    let mut empty = wake(1);
    empty.payload = None;
    assert_eq!(
        outcome(&send(&core, Role::Chat, empty).await),
        (SendOutcome::Rejected, RejectReason::Payload)
    );
    let mut no_target = wake(1);
    no_target.target = None;
    assert_eq!(
        outcome(&send(&core, Role::Chat, no_target).await),
        (SendOutcome::Rejected, RejectReason::Platform)
    );
    assert!(fake.calls().is_empty());
}

// spec: push-notifier/rate-ceilings-per-token-and-per-role
#[tokio::test]
async fn a_compromised_caller_flooding_one_phone_sends_at_most_the_minute_ceiling() {
    let fake = FakeDeliver::new(Delivery::Sent);
    let core = core(fake.clone());
    let mut sent = 0;
    let mut later = 0;
    for _ in 0..50 {
        let response = send(&core, Role::Chat, wake(1)).await;
        match response.outcome() {
            SendOutcome::Sent => sent += 1,
            SendOutcome::RetryLater => {
                assert!(response.retry_after.is_some());
                later += 1;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(sent, protocol::push_notifier::NOTIFY_TOKEN_PER_MINUTE);
    assert_eq!(later, 50 - sent);
    assert_eq!(fake.calls().len(), sent);
    // The game role's own count is separate.
    assert_eq!(
        send(&core, Role::Game, sealed()).await.outcome(),
        SendOutcome::Sent
    );
}
