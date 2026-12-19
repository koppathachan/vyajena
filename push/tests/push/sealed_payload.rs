//! push-notifier: The notifier builds every payload from a closed allow-list. The
//! wake body is unchanged, the sealed body has its fixed shapes, and the
//! allow-list of each kind refuses anything else.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use protocol::push_notifier::{SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES};
use push::Payload;
use push::payload::{self, Kind};
use serde_json::{Value, json};

fn kid() -> Vec<u8> {
    vec![7; SEALED_PUSH_KID_BYTES]
}

fn ct() -> Vec<u8> {
    (0..SEALED_PUSH_CIPHERTEXT_BYTES).map(|i| i as u8).collect()
}

fn sealed() -> Payload {
    Payload::Sealed {
        kid: kid(),
        ciphertext: ct(),
    }
}

// spec: push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list
#[test]
fn the_wake_body_is_byte_identical_to_the_chat_servers() {
    let apns = payload::apns_body(&Payload::Wake { queued: 3 }).expect("allowed");
    assert_eq!(
        serde_json::to_string(&apns).expect("json"),
        r#"{"aps":{"alert":{"body":"New message"},"mutable-content":1,"sound":"default"},"queued":3}"#
    );
    let fcm = payload::fcm_body("bob-phone", &Payload::Wake { queued: 3 }).expect("allowed");
    assert_eq!(
        serde_json::to_string(&fcm).expect("json"),
        r#"{"message":{"android":{"collapse_key":"wake","priority":"HIGH","ttl":"86400s"},"data":{"wake":"1"},"token":"bob-phone"}}"#
    );
}

// spec: push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list
#[test]
fn the_sealed_apns_body_is_the_fallback_mutable_content_k_and_e_only() {
    let body = payload::apns_body(&sealed()).expect("allowed");
    assert_eq!(
        body,
        json!({
            "aps": { "alert": { "body": "Game update" }, "sound": "default", "mutable-content": 1 },
            "k": URL_SAFE_NO_PAD.encode(kid()),
            "e": URL_SAFE_NO_PAD.encode(ct()),
        })
    );
    assert!(
        body.get("queued").is_none(),
        "a sealed body never carries queued"
    );
    assert_eq!(Kind::Sealed.collapse_key(), "game");
    assert_eq!(Kind::Wake.collapse_key(), "wake");
}

// spec: push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list
#[test]
fn the_sealed_fcm_body_is_a_high_priority_data_message_with_g_and_k_only() {
    let body = payload::fcm_body("alice-phone", &sealed()).expect("allowed");
    assert_eq!(
        body,
        json!({
            "message": {
                "token": "alice-phone",
                "data": { "g": URL_SAFE_NO_PAD.encode(ct()), "k": URL_SAFE_NO_PAD.encode(kid()) },
                "android": { "priority": "HIGH", "ttl": "86400s", "collapse_key": "game" },
            }
        })
    );
    assert!(body["message"].get("notification").is_none());
}

// spec: push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list
#[test]
fn the_allow_list_refuses_extra_fields_other_texts_queued_and_wrong_sizes() {
    let good = payload::apns_sealed(&kid(), &ct());
    assert!(payload::is_allowed(Kind::Sealed, &good));
    // A sealed body is not a wake, and the reverse.
    assert!(!payload::is_allowed(Kind::Wake, &good));
    assert!(!payload::is_allowed(Kind::Sealed, &payload::apns(1)));

    let mut changes: Vec<Value> = Vec::new();
    let mut extra = good.clone();
    extra["room"] = json!("Room");
    changes.push(extra);
    let mut text = good.clone();
    text["aps"]["alert"]["body"] = json!("Your turn in Room");
    changes.push(text);
    let mut queued = good.clone();
    queued["queued"] = json!(1);
    changes.push(queued);
    let mut missing = good.clone();
    missing.as_object_mut().expect("object").remove("k");
    changes.push(missing);
    for bad in changes {
        assert!(!payload::is_allowed(Kind::Sealed, &bad), "{bad}");
    }

    for (k, e) in [
        (vec![7; SEALED_PUSH_KID_BYTES - 1], ct()),
        (kid(), ct()[1..].to_vec()),
        (kid(), [ct(), vec![0]].concat()),
    ] {
        assert!(!payload::sealed_sizes_ok(&k, &e));
        let p = Payload::Sealed {
            kid: k,
            ciphertext: e,
        };
        assert!(payload::apns_body(&p).is_none());
        assert!(payload::fcm_body("t", &p).is_none());
    }

    let mut fcm = payload::fcm_sealed("t", &kid(), &ct());
    fcm["message"]["data"]["wake"] = json!("1");
    assert!(!payload::is_allowed(Kind::Sealed, &fcm));
    let mut fcm = payload::fcm_sealed("t", &kid(), &ct());
    fcm["message"]["android"]["collapse_key"] = json!("wake");
    assert!(!payload::is_allowed(Kind::Sealed, &fcm));
}
