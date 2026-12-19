//! push-notifier: The notifier retries and reports one outcome, with the real
//! providers pointed at fake APNs and FCM servers.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use notifier::pb::{self, RejectReason, SendOutcome};
use notifier::{Core, Role};
use push::{Credentials, Providers, PushSettings};

use crate::push_support::{
    FakeServer, Reply, apns_key, credentials_dir, default_reply, options, service_account_json,
    write_key,
};
use crate::support::{outcome, token, wake};

struct World {
    apns: FakeServer,
    fcm: FakeServer,
    core: Core,
}

async fn world(with_fcm: bool) -> World {
    let fcm = FakeServer::start().await;
    let apns = FakeServer::start().await;
    let sandbox = FakeServer::start().await;
    let dir = credentials_dir();
    write_key(dir.path(), "AuthKey_ABC123DEFG.p8", &apns_key().0);
    if with_fcm {
        write_key(
            dir.path(),
            "fcm-service-account.json",
            &service_account_json(&fcm),
        );
    }
    let settings = PushSettings::from_toml(
        "credentials_dir = \".\"\napns_team_id = \"XMVHK3YASX\"\napns_topic = \"com.purplechaamba.vyajena\"\n",
        dir.path(),
    )
    .expect("settings");
    let options = options(&fcm, &apns, &sandbox);
    let providers = Providers::new(
        Credentials::load(dir.path()).expect("credentials"),
        &settings,
        &options,
    )
    .expect("providers");
    let core = Core::new(Arc::new(providers), options.max_wait).expect("core");
    World { apns, fcm, core }
}

// spec: push-notifier/the-notifier-retries-and-reports-one-outcome
#[tokio::test]
async fn apns_overloaded_twice_then_accepting_is_sent_after_backoff() {
    let w = world(false).await;
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    w.apns.respond(move |_| {
        if seen.fetch_add(1, Ordering::SeqCst) < 2 {
            Reply::new(429, r#"{"reason":"TooManyRequests"}"#)
        } else {
            Reply::new(200, "")
        }
    });
    let response = w.core.send(Role::Chat, wake(1)).await;
    assert_eq!(response.outcome(), SendOutcome::Sent);
    assert_eq!(w.apns.requests().len(), 3);
}

// spec: push-notifier/the-notifier-retries-and-reports-one-outcome
#[tokio::test]
async fn server_errors_past_the_retries_answer_retry_later() {
    let w = world(false).await;
    w.apns.respond(|_| Reply::new(503, ""));
    let response = w.core.send(Role::Chat, wake(1)).await;
    assert_eq!(response.outcome(), SendOutcome::RetryLater);
    assert!(response.retry_after.is_some());
}

// spec: push-notifier/the-notifier-retries-and-reports-one-outcome
#[tokio::test]
async fn an_unregistered_fcm_token_is_token_invalid() {
    let w = world(true).await;
    w.fcm.respond(|req| {
        if req.path == "/token" {
            default_reply(req)
        } else {
            Reply::new(
                404,
                r#"{"error":{"code":404,"status":"NOT_FOUND","details":[{"errorCode":"UNREGISTERED"}]}}"#,
            )
        }
    });
    let mut request = wake(1);
    request.target = token(pb::PushPlatform::Fcm, "bobs-tablet");
    assert_eq!(
        w.core.send(Role::Chat, request).await.outcome(),
        SendOutcome::TokenInvalid
    );
}

// spec: push-notifier/the-notifier-retries-and-reports-one-outcome
#[tokio::test]
async fn no_credentials_or_an_unknown_platform_is_rejected() {
    let w = world(false).await;
    let mut request = wake(1);
    request.target = token(pb::PushPlatform::Fcm, "bobs-tablet");
    assert_eq!(
        outcome(&w.core.send(Role::Chat, request).await),
        (SendOutcome::Rejected, RejectReason::NoCredentials)
    );
    let mut request = wake(1);
    request.target = token(pb::PushPlatform::Unspecified, "x");
    assert_eq!(
        outcome(&w.core.send(Role::Chat, request).await),
        (SendOutcome::Rejected, RejectReason::Platform)
    );
    assert!(w.fcm.requests().is_empty());
}
