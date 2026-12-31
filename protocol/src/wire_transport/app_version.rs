//! wire-transport: Minimum app version is enforced. How an app states its
//! version on every request, and the comparison the server applies against its
//! configured minimum (change `referee-always-on`, design D1).

use std::cmp::Ordering;

/// The `user-agent` product name an app states its version under:
/// `vyajena-app/<version>`.
pub const USER_AGENT_PRODUCT: &str = "vyajena-app";

/// The oldest app release the server, the core and the app support
/// (wire-transport: Oldest supported app).
pub const OLDEST_SUPPORTED_APP: &str = "1.21.0";

/// The response metadata key that carries the server's minimum app version
/// when it refuses an app below it.
pub const MIN_APP_VERSION_METADATA_KEY: &str = "x-vyajena-min-app-version";

/// The `user-agent` product token an app sends for `version`.
pub fn user_agent(version: &str) -> String {
    format!("{USER_AGENT_PRODUCT}/{version}")
}

/// The app version a `user-agent` header states, if it has a
/// `vyajena-app/<version>` product token. Other products (the gRPC library's
/// own token) are skipped.
pub fn from_user_agent(header: &str) -> Option<&str> {
    header.split_ascii_whitespace().find_map(|token| {
        token
            .strip_prefix(USER_AGENT_PRODUCT)
            .and_then(|rest| rest.strip_prefix('/'))
            .filter(|version| !version.is_empty())
    })
}

/// `version` as `major.minor.patch` numbers: build metadata after the first
/// `+` is dropped, a missing component is 0, and every component must be all
/// ASCII digits. `None` for an empty or non-numeric version.
pub fn parse(version: &str) -> Option<[u64; 3]> {
    let core = version.split_once('+').map_or(version, |(core, _)| core);
    if core.is_empty() {
        return None;
    }
    let mut parts = [0u64; 3];
    for (index, component) in core.split('.').enumerate() {
        if component.is_empty() || !component.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let value = component.parse().ok()?;
        match parts.get_mut(index) {
            Some(slot) => *slot = value,
            None if value == 0 => {}
            None => return None,
        }
    }
    Some(parts)
}

/// Whether a server whose minimum is `min` (`None`: unset) serves apps older than
/// [`OLDEST_SUPPORTED_APP`].
pub fn serves_unsupported_apps(min: Option<&str>) -> bool {
    !meets_minimum(min, OLDEST_SUPPORTED_APP)
}

/// Whether an app that stated `running` (`None` when it stated nothing) may be
/// served by a server whose minimum is `min`. Fail-closed: a missing or
/// unparseable running version is refused. An unparseable minimum enforces
/// nothing (the server's config accepts only dotted numeric versions).
pub fn meets_minimum(running: Option<&str>, min: &str) -> bool {
    let Some(min) = parse(min) else {
        return true;
    };
    running
        .and_then(parse)
        .is_some_and(|running| running.cmp(&min) != Ordering::Less)
}
