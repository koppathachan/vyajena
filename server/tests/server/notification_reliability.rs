//! notification-reliability: the server re-pings a device whose stream is lost
//! while it still has an undelivered backlog (D1), and keeps nudging an offline
//! device with a backlog on each sweep, rate-limited and bounded, with the
//! attempt budget kept durably so it survives a restart (D2, D5).

use std::time::Duration;

use crate::support::clients::TestDevice;
use crate::support::harness::{Conn, TestServer, authed};
use crate::support::messaging::{
    Stream, add_over_stream, offline, reconnect, say, wait_offline, world,
};
use crate::support::{Check, pb};
use protocol::message_delivery::CATCH_UP_MAX;
use server::messaging::send_trailing_pings;
use server::push::{PingClass, PingLimiter, Skip, SkipLog, Take, alert_again};

const MINUTE: Duration = Duration::from_secs(61);

async fn set_token(conn: &Conn, device: &TestDevice, token: &str) {
    conn.devices()
        .update_push_token(authed(
            device.token(),
            pb::UpdatePushTokenRequest {
                push_token: Some(pb::PushToken {
                    platform: pb::PushPlatform::Fcm as i32,
                    token: token.to_owned(),
                }),
            },
        ))
        .await
        .check("UpdatePushToken");
}

/// Waits for `device` to have `expected` pings, then checks no more come.
async fn pings_settle(server: &TestServer, device: &TestDevice, expected: usize) {
    let deadline = tokio::time::Instant::now() + crate::support::messaging::WAIT;
    while server.pushes.count(&device.device_id) < expected {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{} of {expected} pings",
            server.pushes.count(&device.device_id)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(server.pushes.count(&device.device_id), expected);
}

// spec: message-delivery/re-ping-on-stream-loss
#[tokio::test]
async fn a_backlog_at_stream_loss_gets_a_catch_up_ping() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    // Queued while the phone's stream is open (the zombie window): delivered on
    // the stream, so no store-time ping, and the phone never acks it.
    say(&mut w.admin, &mut w.admin_stream, b"while open").await;
    // The stream is lost with that entry still undelivered.
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    // The reap finds the backlog and sends one catch-up wake push.
    pings_settle(&w.server, &w.phone, 1).await;
    let (device_id, token) = w.server.pushes.sent()[0].clone();
    assert_eq!(device_id, w.phone.device_id);
    assert_eq!(token.token, "phone-fcm-token");
}

// spec: message-delivery/re-ping-on-stream-loss
#[tokio::test]
async fn a_stream_closing_with_no_backlog_gets_no_ping() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    // The phone is caught up (it acked its Welcome). Closing its stream must
    // not ping it: there is nothing undelivered.
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    pings_settle(&w.server, &w.phone, 0).await;
}

// spec: message-delivery/sweep-catch-up-ping
#[tokio::test]
async fn a_lost_ping_is_retried_by_the_sweep() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    // Offline when the message lands: one store-time wake push, which we treat
    // as lost (the phone stays offline with the message undelivered).
    say(&mut w.admin, &mut w.admin_stream, b"queued").await;
    pings_settle(&w.server, &w.phone, 1).await;
    // A later sweep sends another, within the one-per-60 s limit.
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 2).await;
}

// spec: message-delivery/catch-up-stops-when-drained
#[tokio::test]
async fn catch_up_stops_once_the_backlog_drains() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 2).await;

    // The phone reconnects, catches up, acks and drains its queue.
    let mut phone_stream = reconnect(&w.conn, &mut w.phone).await;
    let env = phone_stream.envelope().await;
    assert_eq!(w.phone.read_message(&env.ciphertext), b"m1");
    phone_stream.ack(env.server_seq).await;
    phone_stream.sync().await;
    // It goes offline again with nothing left undelivered.
    drop(phone_stream);
    wait_offline(&w.server, &w.phone).await;

    // A later sweep requests no further catch-up push.
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 2).await;
}

// spec: message-delivery/sweep-catch-up-ping
#[tokio::test]
async fn a_connected_device_is_never_swept_pinged() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    // The phone stays connected but leaves the message unacked (a backlog).
    say(&mut w.admin, &mut w.admin_stream, b"on the stream").await;
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    // Connected: it receives on its stream and the sweep never pings it.
    pings_settle(&w.server, &w.phone, 0).await;
}

// spec: message-delivery/sweep-catch-up-ping
#[tokio::test]
async fn catch_up_is_bounded_then_stops() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;

    let mut expected = 1usize;
    for _ in 0..CATCH_UP_MAX {
        w.server.clock.advance(MINUTE);
        w.server.sweep().await;
        expected += 1;
        pings_settle(&w.server, &w.phone, expected).await;
    }
    // The bound is reached: further sweeps send nothing more.
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, expected).await;
}

// spec: message-delivery/catch-up-bound-survives-restart
#[tokio::test]
async fn the_attempt_bound_survives_a_restart() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;

    let mut expected = 1usize;
    for _ in 0..CATCH_UP_MAX {
        w.server.clock.advance(MINUTE);
        w.server.sweep().await;
        expected += 1;
        pings_settle(&w.server, &w.phone, expected).await;
    }

    // Restart with the same database, clock and push recorder. The attempt
    // count is durable, so a fresh server does not resume catch-up pings even
    // though its in-memory rate limiter is reset.
    w.server.restart().await;
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, expected).await;
}

/// A hex APNs token, as an iPhone registers it.
const APNS_TOKEN: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

async fn set_apns_token(conn: &Conn, device: &TestDevice) {
    conn.devices()
        .update_push_token(authed(
            device.token(),
            pb::UpdatePushTokenRequest {
                push_token: Some(pb::PushToken {
                    platform: pb::PushPlatform::Apns as i32,
                    token: APNS_TOKEN.to_owned(),
                }),
            },
        ))
        .await
        .check("UpdatePushToken");
}

fn token(platform: pb::PushPlatform) -> server::pb::PushToken {
    server::pb::PushToken {
        platform: platform as i32,
        token: APNS_TOKEN.to_owned(),
    }
}

// spec: message-delivery/an-alerted-backlog-is-not-re-alerted
#[test]
fn an_apns_alert_is_repeated_only_for_newer_entries() {
    let apns = token(pb::PushPlatform::Apns);
    assert!(alert_again(&apns, Some(7), None), "never alerted");
    assert!(!alert_again(&apns, Some(7), Some(7)), "already announced");
    assert!(!alert_again(&apns, Some(5), Some(7)), "older than the mark");
    assert!(alert_again(&apns, Some(8), Some(7)), "a newer message");
    assert!(alert_again(&apns, None, Some(7)), "no notifiable backlog");
}

// spec: message-delivery/an-alerted-backlog-is-not-re-alerted
#[test]
fn an_fcm_wake_is_never_held_back() {
    let fcm = token(pb::PushPlatform::Fcm);
    assert!(alert_again(&fcm, Some(7), Some(7)));
    assert!(alert_again(&fcm, Some(5), Some(7)));
}

// spec: message-delivery/an-alerted-backlog-is-not-re-alerted
#[tokio::test]
async fn one_message_gives_an_iphone_one_alert() {
    let mut w = world().await;
    set_apns_token(&w.conn, &w.phone).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;

    // The platform accepted it: no sweep alerts the same backlog again.
    for _ in 0..=CATCH_UP_MAX {
        w.server.clock.advance(MINUTE);
        w.server.sweep().await;
    }
    pings_settle(&w.server, &w.phone, 1).await;

    // A new message is announced once more, with both queued. The minutes
    // advanced may have idled the admin's stream out: it reconnects first.
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    say(&mut w.admin, &mut w.admin_stream, b"m2").await;
    pings_settle(&w.server, &w.phone, 2).await;
    assert_eq!(w.server.pushes.queued(&w.phone.device_id), vec![1, 2]);
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 2).await;
}

// spec: message-delivery/sweep-catch-up-wake-ping
#[tokio::test]
async fn a_dropped_iphone_alert_is_retried_by_the_sweep() {
    let mut w = world().await;
    set_apns_token(&w.conn, &w.phone).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    w.server.pushes.answer_not_sent(APNS_TOKEN, true);
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;

    // Not sent: the next sweep retries, and once accepted it stops.
    w.server.pushes.answer_not_sent(APNS_TOKEN, false);
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 2).await;
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 2).await;
}

// spec: message-delivery/own-messages-do-not-alert
#[tokio::test]
async fn a_message_sent_from_the_desktop_does_not_alert_the_own_phone() {
    let mut w = world().await;
    // Alice's second device, her phone, joins the group and goes offline.
    let mut own_phone = crate::support::link_device(&w.conn, &w.alice, &w.laptop).await;
    own_phone.upload_key_packages(&w.conn, 10).await;
    let mut own_phone_stream = Stream::open(&w.conn, &own_phone).await;
    let key_packages = w
        .conn
        .keys()
        .fetch_key_packages(authed(
            w.laptop.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(w.alice.pb_user_id()),
                device_ids: vec![own_phone.device_id.to_vec()],
                group_id: Vec::new(),
            },
        ))
        .await
        .check("FetchKeyPackages")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect::<Vec<_>>();
    add_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        &key_packages,
        &mut [
            (&mut w.admin, &mut w.admin_stream),
            (&mut w.phone, &mut w.phone_stream),
        ],
        &mut [(&mut own_phone, &mut own_phone_stream)],
    )
    .await;
    own_phone_stream.sync().await;
    set_apns_token(&w.conn, &own_phone).await;
    drop(own_phone_stream);
    wait_offline(&w.server, &own_phone).await;

    // Alice writes from her laptop: her own phone is not alerted, now or by a sweep.
    say(&mut w.laptop, &mut w.laptop_stream, b"from my desktop").await;
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &own_phone, 0).await;

    // The admin writes: her phone is alerted once, for that message only.
    w.server.clock.advance(MINUTE);
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    say(&mut w.admin, &mut w.admin_stream, b"from the admin").await;
    pings_settle(&w.server, &own_phone, 1).await;
    assert_eq!(w.server.pushes.queued(&own_phone.device_id), vec![1]);
}

/// Longer than the message interval.
const INTERVAL_OVER: Duration = Duration::from_secs(11);

// spec: message-delivery/an-alerted-backlog-is-not-re-alerted
// spec: message-delivery/re-ping-on-stream-loss-with-a-backlog
#[tokio::test]
async fn an_iphone_opened_without_delivery_is_alerted_once_more() {
    let mut w = world().await;
    set_apns_token(&w.conn, &w.phone).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;

    // Opened and closed again without an ack: one more alert per such open.
    for expected in 2..=3 {
        w.server.clock.advance(INTERVAL_OVER);
        drop(reconnect(&w.conn, &mut w.phone).await);
        wait_offline(&w.server, &w.phone).await;
        pings_settle(&w.server, &w.phone, expected).await;
    }

    // It stays closed: no sweep alerts it again.
    for _ in 0..=CATCH_UP_MAX {
        w.server.clock.advance(MINUTE);
        w.server.sweep().await;
        send_trailing_pings(&w.server.state);
    }
    pings_settle(&w.server, &w.phone, 3).await;

    // Opened and delivered: nothing more.
    let mut stream = reconnect(&w.conn, &mut w.phone).await;
    let got = stream.envelope().await;
    stream.ack(got.server_seq).await;
    stream.sync().await;
    drop(stream);
    wait_offline(&w.server, &w.phone).await;
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, 3).await;
}

// spec: message-delivery/a-rate-limited-message-gets-one-trailing-ping
#[tokio::test]
async fn a_burst_gives_an_iphone_one_alert_and_one_trailing_alert() {
    let mut w = world().await;
    set_apns_token(&w.conn, &w.phone).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;
    for text in [b"m2", b"m3", b"m4", b"m5"] {
        w.server.clock.advance(Duration::from_secs(1));
        say(&mut w.admin, &mut w.admin_stream, text).await;
    }
    pings_settle(&w.server, &w.phone, 1).await;

    // The interval ends: the server's own task sends the trailing alert.
    w.server.clock.advance(INTERVAL_OVER);
    pings_settle(&w.server, &w.phone, 2).await;
    assert_eq!(w.server.pushes.queued(&w.phone.device_id), [1, 5]);
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    send_trailing_pings(&w.server.state);
    pings_settle(&w.server, &w.phone, 2).await;
}

// spec: message-delivery/a-rate-limited-message-gets-one-trailing-ping
#[tokio::test]
async fn a_message_delivered_inside_the_interval_gets_no_trailing_alert() {
    let mut w = world().await;
    set_apns_token(&w.conn, &w.phone).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;
    let newest = say(&mut w.admin, &mut w.admin_stream, b"m2").await;
    pings_settle(&w.server, &w.phone, 1).await;

    let mut stream = reconnect(&w.conn, &mut w.phone).await;
    stream.envelope().await;
    stream.envelope().await;
    stream.ack(newest).await;
    stream.sync().await;
    drop(stream);
    wait_offline(&w.server, &w.phone).await;
    w.server.clock.advance(INTERVAL_OVER);
    send_trailing_pings(&w.server.state);
    pings_settle(&w.server, &w.phone, 1).await;
}

// spec: message-delivery/sweep-catch-up-wake-ping
#[tokio::test]
async fn a_rate_limited_sweep_spends_no_attempt() {
    let mut w = world().await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"m1").await;
    pings_settle(&w.server, &w.phone, 1).await;

    // Every one of these sweeps is inside the nudge interval.
    for _ in 0..=CATCH_UP_MAX {
        w.server.sweep().await;
    }
    pings_settle(&w.server, &w.phone, 1).await;

    // The whole budget is still there.
    let mut expected = 1usize;
    for _ in 0..CATCH_UP_MAX {
        w.server.clock.advance(MINUTE);
        w.server.sweep().await;
        expected += 1;
        pings_settle(&w.server, &w.phone, expected).await;
    }
    w.server.clock.advance(MINUTE);
    w.server.sweep().await;
    pings_settle(&w.server, &w.phone, expected).await;
}

// spec: message-delivery/a-rate-limited-message-gets-one-trailing-ping
#[test]
fn the_limiter_owes_one_trailing_ping_per_interval() {
    let limiter = PingLimiter::default();
    let device = [7; 16];
    let start = std::time::SystemTime::UNIX_EPOCH + MINUTE;
    let at = |secs| start + Duration::from_secs(secs);
    let take = |secs, class, newest| {
        limiter.take(
            &device,
            at(secs),
            class,
            Some(newest),
            Duration::from_secs(10),
            Duration::from_secs(60),
        )
    };
    assert_eq!(take(0, PingClass::Message, 1), Take::Allowed);
    assert_eq!(take(3, PingClass::Message, 2), Take::Deferred);
    assert_eq!(take(4, PingClass::Message, 3), Take::AlreadyDeferred);
    assert_eq!(take(5, PingClass::Nudge, 3), Take::Dropped);
    assert!(limiter.due(at(9)).is_empty(), "still inside the interval");
    assert_eq!(limiter.due(at(10)), [device]);
    assert!(limiter.due(at(10)).is_empty(), "owed once");

    // The trailing ping starts the next interval.
    assert_eq!(take(10, PingClass::Message, 3), Take::Allowed);
    assert_eq!(take(12, PingClass::Message, 4), Take::Deferred);
    // A ping that covers the owed entry settles it.
    assert_eq!(take(20, PingClass::Message, 5), Take::Allowed);
    assert!(limiter.due(at(40)).is_empty());

    // One that does not cover it leaves it owed.
    assert_eq!(take(21, PingClass::Message, 7), Take::Deferred);
    assert_eq!(take(80, PingClass::Nudge, 6), Take::Allowed);
    assert_eq!(limiter.due(at(80)), [device]);
}

// spec: message-delivery/a-skipped-alert-is-traceable
#[test]
fn a_repeated_skip_is_logged_once() {
    let skips = SkipLog::default();
    let (one, other) = ([1; 16], [2; 16]);
    assert!(skips.is_news(&one, Skip::Alerted, Some(5)));
    assert!(!skips.is_news(&one, Skip::Alerted, Some(5)), "same again");
    assert!(skips.is_news(&other, Skip::Alerted, Some(5)));
    assert!(skips.is_news(&one, Skip::Alerted, Some(6)), "a new message");
    assert!(skips.is_news(&one, Skip::Deferred, Some(6)), "a new reason");
    skips.clear(&one);
    assert!(skips.is_news(&one, Skip::Deferred, Some(6)), "pinged since");
}
