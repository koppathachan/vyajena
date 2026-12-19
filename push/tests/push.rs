// Single integration-test binary for the push crate: each area is a module under
// tests/push/; the fake APNs/FCM servers live in tests/support/ (also used by the
// notifier's and the server's tests through #[path]). spec: tags stay on the
// test fns inside each module.

mod support;

#[path = "push/apns.rs"]
mod apns;
#[path = "push/config.rs"]
mod config;
#[path = "push/fcm.rs"]
mod fcm;
#[path = "push/notifier_config.rs"]
mod notifier_config;
#[path = "push/payload.rs"]
mod payload;
#[path = "push/proxy.rs"]
mod proxy;
#[path = "push/sealed_payload.rs"]
mod sealed_payload;
