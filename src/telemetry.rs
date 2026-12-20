//! Sentry error and performance monitoring.
//!
//! Sentry is on when a DSN is built in (the `SENTRY_DSN` environment variable
//! at compile time) or given at run time in `THORNVALE_SENTRY_DSN`. Players
//! can turn crash reports and performance data off separately in the pause
//! menu; both switches take effect immediately.

use crate::settings::Settings;
use sentry::protocol::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static CRASH_REPORTS: AtomicBool = AtomicBool::new(false);
static PERFORMANCE: AtomicBool = AtomicBool::new(false);

/// How often one frame is traced, in seconds.
const FRAME_SAMPLE_INTERVAL: f64 = 30.0;

pub fn version() -> &'static str {
    match option_env!("APP_VERSION_NAME") {
        Some(v) if !v.is_empty() => v,
        _ => env!("CARGO_PKG_VERSION"),
    }
}

fn dsn() -> Option<String> {
    let runtime = std::env::var("THORNVALE_SENTRY_DSN").ok();
    let built_in = option_env!("SENTRY_DSN").map(str::to_owned);
    runtime
        .or(built_in)
        .map(|d| d.trim().to_owned())
        .filter(|d| !d.is_empty())
}

pub struct Telemetry {
    guard: Option<sentry::ClientInitGuard>,
    last_frame_sample: f64,
}

impl Telemetry {
    /// Starts Sentry if a DSN is available and the player allows either kind
    /// of reporting.
    pub fn init(settings: &Settings) -> Telemetry {
        let mut t = Telemetry {
            guard: None,
            last_frame_sample: f64::NEG_INFINITY,
        };
        t.apply(settings);
        t
    }

    pub fn enabled(&self) -> bool {
        self.guard.is_some()
    }

    /// Applies the player's choices. Turning a switch off stops sending at
    /// once; turning one on starts the client if it was never started.
    pub fn apply(&mut self, settings: &Settings) {
        CRASH_REPORTS.store(settings.crash_reports, Ordering::Relaxed);
        PERFORMANCE.store(settings.performance, Ordering::Relaxed);
        if self.guard.is_some() || !(settings.crash_reports || settings.performance) {
            return;
        }
        let Some(dsn) = dsn() else {
            return;
        };
        let mut options = sentry::ClientOptions::default();
        options.release = Some(format!("thornvale@{}", version()).into());
        options.environment = Some(
            if cfg!(debug_assertions) {
                "debug"
            } else {
                "production"
            }
            .into(),
        );
        options.before_send = Some(Arc::new(|event| {
            CRASH_REPORTS.load(Ordering::Relaxed).then_some(event)
        }));
        options.traces_sampling_strategy =
            sentry::TracesSamplingStrategy::Function(Arc::new(|_| {
                if PERFORMANCE.load(Ordering::Relaxed) {
                    1.0
                } else {
                    0.0
                }
            }));
        options.auto_session_tracking = settings.crash_reports;
        options.attach_stacktrace = true;
        let guard = sentry::init((dsn, options));
        if !guard.is_enabled() {
            return;
        }
        sentry::configure_scope(|scope| {
            scope.set_tag("platform.os", std::env::consts::OS);
            scope.set_tag("platform.arch", std::env::consts::ARCH);
        });
        // A panic ends the process right after the hook runs, so make sure
        // the report leaves first.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            previous(info);
            if let Some(client) = sentry::Hub::current().client() {
                client.flush(Some(Duration::from_secs(3)));
            }
        }));
        self.guard = Some(guard);
    }

    /// Starts a transaction when performance data is allowed.
    pub fn transaction(&self, name: &str, op: &str) -> Option<sentry::TransactionOrSpan> {
        if self.guard.is_none() || !PERFORMANCE.load(Ordering::Relaxed) {
            return None;
        }
        let ctx = sentry::TransactionContext::new(name, op);
        Some(sentry::start_transaction(ctx).into())
    }

    /// Traces one frame every so often, so slow devices show up in Sentry
    /// without sending a stream of data.
    pub fn sample_frame(&mut self, now: f64) -> Option<FrameTrace> {
        if now - self.last_frame_sample < FRAME_SAMPLE_INTERVAL {
            return None;
        }
        let tx = self.transaction("frame", "game.frame")?;
        self.last_frame_sample = now;
        Some(FrameTrace { tx, span: None })
    }

    pub fn breadcrumb(&self, category: &str, message: &str) {
        if self.guard.is_none() {
            return;
        }
        sentry::add_breadcrumb(sentry::Breadcrumb {
            category: Some(category.into()),
            message: Some(message.into()),
            ..Default::default()
        });
    }

    /// Reports a problem that the game recovered from, such as a save that
    /// could not be written.
    pub fn error(&self, message: &str) {
        if self.guard.is_some() {
            sentry::capture_message(message, sentry::Level::Error);
        }
    }

    pub fn set_tag(&self, key: &str, value: &str) {
        if self.guard.is_some() {
            sentry::configure_scope(|s| s.set_tag(key, value));
        }
    }

    pub fn flush(&self) {
        if let Some(client) = sentry::Hub::current().client() {
            client.flush(Some(Duration::from_secs(2)));
        }
    }
}

/// One traced frame, with a span per phase.
pub struct FrameTrace {
    tx: sentry::TransactionOrSpan,
    span: Option<sentry::Span>,
}

impl FrameTrace {
    pub fn phase(&mut self, op: &str) {
        if let Some(span) = self.span.take() {
            span.finish();
        }
        self.span = Some(self.tx.start_child(op, op));
    }

    pub fn finish(mut self, fps: i32, entities: usize, level: &str) {
        if let Some(span) = self.span.take() {
            span.finish();
        }
        self.tx.set_data("fps", Value::from(fps));
        self.tx.set_data("entities", Value::from(entities as u64));
        self.tx.set_tag("level", level);
        self.tx.finish();
    }
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.flush();
    }
}
