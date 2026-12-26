// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q819: what `ferroan_log::install`'s `AlreadyInstalled` still means.
//!
//! A second `install` in one process re-points the slot the first one won instead
//! of answering this, so the error now names a single case: something outside
//! `ferroan-log` took the process's one tracing default first. That is the case
//! this binary sets up on purpose, and the two things it requires are that the
//! refusal still arrives and that the default which caused it is untouched by
//! the attempt — `install` opens a hub, re-points the redactor and installs the
//! panic hook before it reaches `try_init`, and a refusal that left half of
//! those behind would be worse than one that never started.
//!
//! It is a file of its own and not a test in `crates/ferroan-log/src/lib.rs`
//! because `tracing_core`'s default is process-wide and nothing can release it:
//! the binary that lets `install` succeed once cannot also be the one that lets
//! a foreign default stand. `cargo test` runs a crate's lib tests and its
//! integration tests as two binaries, which is the whole reason the split is
//! available.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use ferroan_config::Config;

/// Records what the process's one default subscriber is given, so a test can say
/// whether the refusal left it working.
#[derive(Default)]
struct Recorder {
    lines: Arc<Mutex<Vec<String>>>,
}

impl tracing::Subscriber for Recorder {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        metadata.target().contains("q819")
    }

    fn register_callsite(
        &self,
        _: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::always()
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(0)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        if !self.enabled(event.metadata()) {
            return;
        }
        let mut text = String::new();
        event.record(&mut Collector(&mut text));
        self.lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(text);
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Every field of an event as `name=value`, which is enough to tell one message
/// from another and needs no formatting the subscriber does not own.
struct Collector<'a>(&'a mut String);

impl tracing::field::Visit for Collector<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        let _ = write!(self.0, "{}={value:?}", field.name());
    }
}

#[test]
fn a_subscriber_from_outside_this_crate_is_still_refused_and_still_works() {
    let recorder = Recorder::default();
    let lines = Arc::clone(&recorder.lines);
    tracing::subscriber::set_global_default(recorder)
        .expect("no default stands before the first test in this binary");

    let mut config = Config::default();
    config.set("Logging", "Default", "debug");
    let settings =
        ferroan_log::Settings::from_config("ferroan-log", &config, None, None).expect("settings");

    for attempt in 1..=2 {
        let refused = ferroan_log::install(&settings);
        assert!(
            matches!(refused, Err(ferroan_log::LogError::AlreadyInstalled)),
            "attempt {attempt} was not refused with AlreadyInstalled"
        );
    }

    tracing::info!(target: "q819", "still the foreign default's");
    let seen = lines.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        seen.len(),
        1,
        "the refused attempt disturbed the default that caused it: {seen:?}"
    );
    assert!(
        seen[0].contains("still the foreign default's"),
        "the line the foreign default kept is not the one this test wrote: {:?}",
        seen[0]
    );
}
