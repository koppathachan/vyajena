//! client-runtime: Core logs reach the platform log (change
//! `fix-device-send-wedge`, design D8).
//!
//! A release build of the app had no way to read the core's `tracing` records,
//! so a device that stopped following a group left no trace. [`install`] sets up
//! one process-wide subscriber that writes each record at info and above as one
//! line to the platform log:
//!
//! - Android: logcat, tag [`ANDROID_TAG`] (`adb logcat -s vyajena-core`);
//! - iOS: os_log, subsystem [`OS_LOG_SUBSYSTEM`], category [`OS_LOG_CATEGORY`];
//! - elsewhere (the host, tests): nothing is installed.
//!
//! The core logs ids, epochs, sizes, counts and reasons, never content; this
//! module adds nothing of its own. The logcat call is the only unsafe code, kept
//! to [`platform::write`] on Android.

use std::fmt::{self, Write as _};
use std::sync::Once;

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

/// The logcat tag of the core's lines.
pub const ANDROID_TAG: &str = "vyajena-core";
/// The os_log subsystem of the core's lines.
pub const OS_LOG_SUBSYSTEM: &str = "com.purplechaamba.vyajena";
/// The os_log category of the core's lines.
pub const OS_LOG_CATEGORY: &str = "core";
/// The lowest level forwarded.
pub const LEVEL: LevelFilter = LevelFilter::INFO;

static INSTALL: Once = Once::new();

/// Forwards the core's records to the platform log, once per process. Never
/// fails: if a subscriber is already set (a host process, a test), it is kept.
pub fn install() {
    INSTALL.call_once(|| {
        if let Some(write) = platform::writer() {
            use tracing_subscriber::layer::SubscriberExt as _;
            let subscriber = tracing_subscriber::registry().with(lines(write));
            let _ = tracing::subscriber::set_global_default(subscriber);
        }
    });
}

/// A layer that formats each record at [`LEVEL`] and above as one line,
/// `target: message key=value …`, and hands it to `write`.
pub fn lines<S, W>(write: W) -> impl Layer<S>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
    W: Fn(Level, &str) + Send + Sync + 'static,
{
    Lines { write }.with_filter(LEVEL)
}

struct Lines<W> {
    write: W,
}

impl<S, W> Layer<S> for Lines<W>
where
    S: Subscriber,
    W: Fn(Level, &str) + Send + Sync + 'static,
{
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut line = Line {
            text: format!("{}:", meta.target()),
            fields: String::new(),
        };
        event.record(&mut line);
        line.text.push_str(&line.fields);
        (self.write)(*meta.level(), &line.text);
    }
}

/// The message first, then the other fields in order.
struct Line {
    text: String,
    fields: String,
}

impl Visit for Line {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            let _ = write!(self.text, " {value}");
        } else {
            let _ = write!(self.fields, " {}={value}", field.name());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.text, " {value:?}");
        } else {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }
}

#[cfg(target_os = "android")]
mod platform {
    use std::ffi::CString;

    use android_log_sys::{__android_log_write, LogPriority};
    use tracing::Level;

    pub(super) fn writer() -> Option<impl Fn(Level, &str) + Send + Sync + 'static> {
        let tag = CString::new(super::ANDROID_TAG).ok()?;
        Some(move |level: Level, line: &str| write(&tag, level, line))
    }

    /// One line to logcat. A NUL inside the line ends it early.
    fn write(tag: &CString, level: Level, line: &str) {
        let priority = match level {
            Level::ERROR => LogPriority::ERROR,
            Level::WARN => LogPriority::WARN,
            Level::INFO => LogPriority::INFO,
            Level::DEBUG => LogPriority::DEBUG,
            Level::TRACE => LogPriority::VERBOSE,
        };
        let text = line.split('\0').next().unwrap_or_default();
        let Ok(text) = CString::new(text) else {
            return;
        };
        // SAFETY: both pointers are NUL-terminated strings that outlive the
        // call; liblog copies them.
        #[allow(unsafe_code)]
        unsafe {
            __android_log_write(
                priority as android_log_sys::c_int,
                tag.as_ptr(),
                text.as_ptr(),
            );
        }
    }
}

#[cfg(target_os = "ios")]
mod platform {
    use oslog::{Level as OsLevel, OsLog};
    use tracing::Level;

    pub(super) fn writer() -> Option<impl Fn(Level, &str) + Send + Sync + 'static> {
        let log = OsLog::new(super::OS_LOG_SUBSYSTEM, super::OS_LOG_CATEGORY);
        Some(move |level: Level, line: &str| {
            // os_log keeps `Info` in memory only; `Default` is stored, so a
            // line is still there after the fact.
            let level = match level {
                Level::ERROR => OsLevel::Error,
                Level::WARN | Level::INFO => OsLevel::Default,
                Level::DEBUG | Level::TRACE => OsLevel::Debug,
            };
            log.with_level(level, line);
        })
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod platform {
    use tracing::Level;

    /// No platform log off the phone.
    pub(super) fn writer() -> Option<fn(Level, &str)> {
        None
    }
}
