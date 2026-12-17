//! message-delivery: Wake push payload is content-free and metadata-minimal. The
//! serialized payloads both providers build carry only the wake and the generic
//! string, and the allow-list rejects anything else.

use serde_json::{Value, json};
use server::push::payload;

/// Every string and number anywhere in `value`, flattened.
fn leaves(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => map.values().for_each(|v| leaves(v, out)),
        Value::Array(items) => items.iter().for_each(|v| leaves(v, out)),
        other => out.push(other.to_string()),
    }
}

// spec: message-delivery/wake-push-payload-is-content-free-and-metadata-minimal
#[test]
fn ios_payload_carries_only_a_wake_the_fallback_and_the_queued_count() {
    let body = payload::apns(3);
    assert_eq!(
        body,
        json!({
            "aps": {
                "alert": { "body": "New message" },
                "sound": "default",
                "mutable-content": 1,
            },
            "queued": 3,
        })
    );
    assert!(payload::is_wake_only(&body));
    // Nothing but `aps` and the count.
    assert_eq!(body.as_object().map(|m| m.len()), Some(2));
    // A count is never below one: a wake is for at least one message.
    assert_eq!(payload::apns(0)["queued"], 1);
}

// spec: message-delivery/wake-push-payload-is-content-free-and-metadata-minimal
#[test]
fn android_payload_is_a_data_message_with_no_notification_block() {
    let body = payload::fcm("bob-phone");
    assert_eq!(
        body,
        json!({ "message": {
            "token": "bob-phone",
            "data": { "wake": "1" },
            "android": { "priority": "HIGH", "ttl": "86400s", "collapse_key": "wake" },
        } })
    );
    assert!(payload::is_wake_only(&body));
    assert!(body["message"].get("notification").is_none());
    assert!(body["message"]["android"].get("notification").is_none());
}

// spec: message-delivery/wake-push-payload-is-content-free-and-metadata-minimal
#[test]
fn the_only_count_is_the_ios_queued_number() {
    // The builders take nothing that could carry a group, a sender or content;
    // FCM carries no number at all, and the device counts for itself.
    assert_eq!(payload::fcm("t"), payload::fcm("t"));
    let mut android = Vec::new();
    leaves(&payload::fcm("t"), &mut android);
    assert!(
        android.iter().all(|l| l.parse::<f64>().is_err()),
        "{android:?}"
    );
    let mut ios = Vec::new();
    leaves(&payload::apns(5), &mut ios);
    let mut numbers: Vec<_> = ios.iter().filter(|l| l.parse::<f64>().is_ok()).collect();
    numbers.sort();
    // `mutable-content` and the queued count.
    assert_eq!(numbers, ["1", "5"]);
}

// spec: message-delivery/wake-push-payload-is-content-free-and-metadata-minimal
#[test]
fn the_allow_list_rejects_content_sender_group_id_and_count() {
    for bad in [
        json!({ "aps": { "alert": { "body": "Alice: hi" } } }),
        json!({ "aps": { "alert": { "body": "New message" }, "badge": 3 } }),
        json!({ "aps": { "alert": { "body": "New message" }, "thread-id": "abcd" } }),
        json!({ "aps": { "alert": { "body": "New message" } }, "group_id": "abcd" }),
        json!({ "aps": { "alert": { "body": "New message", "title": "Work" } } }),
        json!({ "message": { "token": "t", "data": { "wake": "1", "count": "5" } } }),
        json!({ "message": { "token": "t", "data": { "wake": "1", "sender": "alice" } } }),
        json!({ "message": { "token": "t", "notification": { "body": "New message" } } }),
        json!({ "message": { "token": "t", "data": { "wake": ["1"] } } }),
        // The count rides only in an APNs body, and only as a positive integer.
        json!({ "message": { "token": "t", "data": { "wake": "1" } }, "queued": 2 }),
        json!({ "aps": { "alert": { "body": "New message" } }, "queued": 0 }),
        json!({ "aps": { "alert": { "body": "New message" } }, "queued": "2" }),
        json!({ "aps": { "alert": { "body": "New message" } }, "queued": -1 }),
    ] {
        assert!(!payload::is_wake_only(&bad), "{bad}");
    }
}
