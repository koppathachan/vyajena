//! push-notifier: Rate ceilings per token and per role.

use std::time::{Duration, SystemTime};

use protocol::push_notifier::{
    Ceiling, NOTIFY_ROLE_PER_MINUTE, NOTIFY_TOKEN_PER_HOUR, NOTIFY_TOKEN_PER_MINUTE, ceiling,
};

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + secs)
}

// spec: push-notifier/rate-ceilings-per-token-and-per-role
#[test]
fn per_token_minute_ceiling_binds_and_frees_as_sends_age() {
    let now = at(3600);
    let sends: Vec<SystemTime> = (0..NOTIFY_TOKEN_PER_MINUTE as u64)
        .map(|i| at(3600 - 50 + i))
        .collect();
    assert_eq!(
        ceiling(&sends[..sends.len() - 1], &[], now),
        Ceiling::Allowed
    );
    // The oldest of the 12 is 50 s old: it leaves the minute in 10 s.
    assert_eq!(
        ceiling(&sends, &[], now),
        Ceiling::Exceeded {
            retry_after: Duration::from_secs(10)
        }
    );
    assert_eq!(ceiling(&sends, &[], at(3600 + 10)), Ceiling::Allowed);
}

// spec: push-notifier/rate-ceilings-per-token-and-per-role
#[test]
fn per_token_hour_ceiling_binds_below_the_minute_ceiling() {
    // 240 sends spread over the last hour, never more than 4 in a minute.
    let now = at(4000);
    let sends: Vec<SystemTime> = (0..NOTIFY_TOKEN_PER_HOUR as u64)
        .map(|i| at(4000 - 3590 + i * 14))
        .collect();
    assert!(matches!(
        ceiling(&sends, &[], now),
        Ceiling::Exceeded { .. }
    ));
    // Sends older than an hour do not count.
    let old: Vec<SystemTime> = (0..NOTIFY_TOKEN_PER_HOUR as u64).map(at).collect();
    assert_eq!(ceiling(&old, &[], at(10_000)), Ceiling::Allowed);
}

// spec: push-notifier/rate-ceilings-per-token-and-per-role
#[test]
fn per_role_ceiling_binds_across_tokens() {
    let now = at(100);
    let role: Vec<SystemTime> = (0..NOTIFY_ROLE_PER_MINUTE).map(|_| at(90)).collect();
    assert_eq!(
        ceiling(&[], &role, now),
        Ceiling::Exceeded {
            retry_after: Duration::from_secs(50)
        }
    );
    assert_eq!(ceiling(&[], &role[1..], now), Ceiling::Allowed);
}

// spec: push-notifier/rate-ceilings-per-token-and-per-role
#[test]
fn a_flood_of_fifty_wakes_sends_at_most_the_minute_ceiling() {
    let mut sent = Vec::new();
    for i in 0..50u64 {
        let now = at(i);
        if ceiling(&sent, &sent, now) == Ceiling::Allowed {
            sent.push(now);
        }
    }
    assert_eq!(sent.len(), NOTIFY_TOKEN_PER_MINUTE);
}
