// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! A log-capture helper that cannot lose a line to another test's thread.
//!
//! [`set_default`] and [`with_default`] are `tracing::subscriber`'s own two,
//! with one addition: the first call in a test binary also registers two
//! dispatchers for the life of the process that are interested in every
//! callsite and keep nothing. [`keep_callsites_interested`] does that
//! registration on its own, for a test that installs its subscriber some other
//! way.
//!
//! # Why the registration is needed
//!
//! `tracing` caches one `Interest` per callsite, recomputed only when that
//! callsite first fires or a new `Dispatch` is built (tracing-core 0.1.36,
//! `callsite.rs`: `register` through `rebuild_callsite_interest`, and
//! `Dispatch::new` through `register_dispatch`). The answer comes from the
//! dispatchers the rebuild finds:
//!
//! - With one dispatcher registered, `Dispatchers::rebuilder` answers
//!   `Rebuilder::JustOne` and asks `dispatcher::get_default` on the *thread
//!   doing the rebuilding* — that thread's scoped default, the global default
//!   when it holds none, and `Dispatch::none()` when the process has no global
//!   default either (`callsite.rs`: `Rebuilder::for_each`; `dispatcher.rs`:
//!   `get_default`, `get_global`).
//! - `Dispatch::none()` is `NoSubscriber`, and `NoSubscriber::register_callsite`
//!   answers `Interest::never()` (`subscriber.rs`).
//! - A rebuild that finds no dispatcher at all falls back to `Interest::never()`
//!   (`callsite.rs`: `rebuild_callsite_interest`'s `unwrap_or_else`).
//! - The event macros skip a callsite whose cached interest is `never` without
//!   asking the current subscriber (tracing 0.1.44, `macros.rs`:
//!   `!interest.is_never() && __is_enabled(...)`).
//!
//! So one test thread reaching a callsite for the first time while it holds no
//! subscriber of its own caches `never` for that callsite **for the whole
//! process**, and every later capture of that line — on any thread, holding a
//! live subscriber — comes back empty. A test that captures a line and a test
//! that merely runs the code under test share the callsite, so which one wins is
//! a race: the capture passes alone and at `--test-threads=1`, and fails under a
//! loaded binary. Q817's `the_admission_logs_the_pins_request_line` lost 10 of
//! 800 runs that way (`docs/found/Q817.md`).
//!
//! # Why two registered dispatchers and not a global default
//!
//! A process-wide *global* default would answer the `JustOne` path too, but
//! `tracing_subscriber`'s `try_init` — which `ferroan_log::install` ends in —
//! answers `AlreadyInstalled` once any global default stands, and the two
//! cannot share one test binary. That was built and measured before this
//! module: `cargo xtask check` reddened on
//! `status::tests::the_monitor_report_command_answers_through_the_console_router`
//! with the console log guard answering `AlreadyInstalled` (912 passed, 1
//! failed), and `docs/found/Q693.md` records the measurement and the decision
//! to keep the global default out.
//!
//! Two registered dispatchers close the same window without touching the global
//! default. `Dispatchers::register_dispatch` drops the registrars whose
//! subscriber is gone, pushes the new one, and sets `has_just_one` to
//! `len <= 1`; two that a `static` holds for the life of the process keep that
//! false for every later registration, so no rebuild takes the `JustOne` path
//! and none resolves through a thread that holds no subscriber. Each rebuild
//! then ANDs every registered dispatcher's answer, and `Interest::and` answers
//! `sometimes` — never `never` — when two subscribers disagree (`subscriber.rs`),
//! so a callsite cannot be cached as uninterested while a dispatcher stands.
//!
//! The registration changes no event routing. `get_default` still prefers the
//! thread's scoped default, and a thread holding none still reaches
//! `NoSubscriber` and captures nothing; [`tests::a_bare_thread_still_captures_nothing`]
//! pins that. Two captures of different widths running at once do not lose a
//! line either: `__is_enabled` asks the *current* subscriber's `enabled`, so
//! each capture still filters by its own level, and only a `never` interest
//! skips an event outright.

use std::sync::OnceLock;

/// The two dispatchers held for the life of the process. A `static` keeps their
/// subscribers alive, so `register_dispatch`'s `retain` never drops them and
/// `has_just_one` stays false from the first registration onwards.
static KEEPERS: OnceLock<[tracing::Dispatch; 2]> = OnceLock::new();

/// Interested in every callsite, keeping nothing. It is never a thread's
/// default, so only `register_callsite` below is ever reached.
struct Discards;

impl tracing::Subscriber for Discards {
    /// Always interested, which is the whole point: a rebuild that finds this
    /// dispatcher cannot resolve to `Interest::never()`.
    fn register_callsite(
        &self,
        _: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::always()
    }

    /// Required by the trait, and unreachable: nothing installs this type as a
    /// default, so no thread ever resolves an event through it.
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        false
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        // The same value `NoSubscriber` answers, which no caller can tell from
        // a span this type never sees.
        tracing::span::Id::from_u64(0xDEAD)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, _: &tracing::Event<'_>) {}

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Registers two always-interested dispatchers for the life of the process,
/// once per test binary, whichever test reaches it first.
///
/// [`set_default`] and [`with_default`] call this, so a test using them needs
/// nothing of its own. A test that builds a `tracing::Dispatch` by hand, or
/// installs a subscriber through some other route, calls this first — otherwise
/// the callsites it fires are the ones the race below can blank.
///
/// This installs no global default: `ferroan_log::install` still gets
/// `try_init` to itself in a binary that installs both (`docs/found/Q693.md`).
pub fn keep_callsites_interested() {
    let _ = KEEPERS.get_or_init(|| {
        [
            tracing::Dispatch::new(Discards),
            tracing::Dispatch::new(Discards),
        ]
    });
}

/// `tracing::subscriber::set_default`, after [`keep_callsites_interested`].
///
/// Returns the guard the test drops when its capture ends, as `tracing`'s own
/// does.
pub fn set_default<S>(subscriber: S) -> tracing::subscriber::DefaultGuard
where
    S: tracing::Subscriber + Send + Sync + 'static,
{
    keep_callsites_interested();
    tracing::subscriber::set_default(subscriber)
}

/// `tracing::subscriber::with_default`, after [`keep_callsites_interested`].
pub fn with_default<S, F, R>(subscriber: S, body: F) -> R
where
    S: tracing::Subscriber + Send + Sync + 'static,
    F: FnOnce() -> R,
{
    keep_callsites_interested();
    tracing::subscriber::with_default(subscriber, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A subscriber that keeps every line it is handed, so a test can require
    /// of the helper what a real capture requires. It keeps INFO and above and
    /// nothing lower, so a capture widened by the helper shows up here.
    struct Lines(Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Lines {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            matches!(
                *metadata.level(),
                tracing::Level::ERROR | tracing::Level::WARN | tracing::Level::INFO
            )
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut message = String::new();
            event.record(&mut Message(&mut message));
            self.0.lock().expect("the lines").push(message);
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    struct Message<'a>(&'a mut String);

    impl tracing::field::Visit for Message<'_> {
        fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
            if field.name() == "message" {
                self.0.push_str(value);
            }
        }

        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" {
                self.0.push_str(&format!("{value:?}"));
            }
        }
    }

    #[test]
    fn a_capture_keeps_its_own_line_and_its_own_level_filter() {
        let lines = Arc::new(Mutex::new(Vec::new()));
        {
            let _guard = set_default(Lines(Arc::clone(&lines)));
            tracing::info!("the captured line");
            tracing::debug!("the line below this subscriber's level");
        }
        assert_eq!(*lines.lock().expect("the lines"), ["the captured line"]);
    }

    #[test]
    fn a_bare_thread_still_captures_nothing() {
        // The registration is not a global default, and must not become one:
        // a thread that holds no scoped default of its own resolves to
        // `NoSubscriber` exactly as it did before this module existed. Were a
        // global default installed here, `ferroan_log::install`'s `try_init`
        // would answer `AlreadyInstalled` in a binary that installs both.
        keep_callsites_interested();
        let reached = std::thread::spawn(|| {
            tracing::dispatcher::get_default(|dispatch| {
                dispatch.is::<tracing::subscriber::NoSubscriber>()
            })
        })
        .join()
        .expect("the bare thread");
        assert!(
            reached,
            "the helper installed a default of its own on a thread holding none"
        );
    }

    #[test]
    fn with_default_captures_and_returns_the_body() {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let answer = with_default(Lines(Arc::clone(&lines)), || {
            tracing::info!("the scoped line");
            7
        });
        assert_eq!(answer, 7);
        assert_eq!(*lines.lock().expect("the lines"), ["the scoped line"]);
    }
}
