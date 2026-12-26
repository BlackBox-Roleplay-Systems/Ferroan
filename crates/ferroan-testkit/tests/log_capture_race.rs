// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The deterministic witness for [`ferroan_testkit::log_capture`], in a test
//! binary of its own.
//!
//! The race needs exactly one dispatcher registered when another thread fires
//! the callsite for the first time: then `tracing`'s `Dispatchers::rebuilder`
//! takes its `JustOne` path and resolves the interest through the *firing*
//! thread, which holds no scoped default of its own and finds no global
//! default, so the answer is `Interest::never()` and the callsite is cached
//! uninterested for the whole process. Any second test in the same binary that
//! installs a subscriber while this one runs makes the registry hold two, the
//! rebuild takes the registry path instead, and the witness passes with or
//! without the fix — a green test that proves nothing. So this file holds one
//! test, and `cargo test -p ferroan-testkit` runs it as its own binary.

use std::sync::{Arc, Mutex};

/// One macro expansion, so the spawned thread and this one fire the *same*
/// callsite — the shape the race needs.
fn emit() {
    tracing::info!("the shared callsite line");
}

/// A subscriber that keeps every line it is handed and nothing below INFO, the
/// width a real capture in this workspace uses.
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
fn a_first_fire_on_another_thread_while_a_capture_is_live_keeps_the_callsite() {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let _guard = ferroan_testkit::log_capture::set_default(Lines(Arc::clone(&lines)));

    // The order the failure happens in: the capture is live on this thread when
    // another thread — one holding no scoped default of its own — fires the same
    // callsite for the first time. Without the registration that first
    // registration caches `never`, and the line this thread emits below is
    // skipped without asking this subscriber, so the capture comes back empty.
    let first = std::thread::spawn(emit);
    first.join().expect("the first fire");
    emit();

    assert_eq!(
        *lines.lock().expect("the lines"),
        ["the shared callsite line"],
        "the other thread's first fire left the callsite uninterested"
    );
}
