// Single integration-test binary for the notifier crate. The fake APNs/FCM
// servers come from the push crate's tests (push/tests/support) through #[path].
// spec: tags stay on the test fns inside each module.

#[path = "../../push/tests/support/mod.rs"]
mod push_support;
mod support;

#[path = "notifier/credentials.rs"]
mod credentials;
#[path = "notifier/end_to_end.rs"]
mod end_to_end;
#[path = "notifier/outcomes.rs"]
mod outcomes;
#[path = "notifier/roles.rs"]
mod roles;
