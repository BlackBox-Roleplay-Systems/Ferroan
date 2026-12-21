// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The NPC chat drop's readout, measured where no sibling can satisfy it.
//!
//! `ferroan_diag`'s counters are process-global, and cargo runs the tests of
//! one binary in parallel threads. A before/after delta measured inside
//! `src/chat.rs`'s test module therefore counts a sibling test's hits as
//! well: that module's own long-line test would pass on a port that dropped
//! the line without reporting it, whenever a sibling raised
//! `script.listen-text-bytes` inside its window. This file is a separate test
//! binary with one test inside it, for the reason
//! `crates/ferroan-http/tests/built_query_readout.rs` gives: the delta across
//! the one call is then exactly this call's.

use ferroan_client::{ChatListener, deliver_npc_chat};
use ferroan_scene::npc::{NpcChat, NpcChatKind};
use ferroan_scripting::{ListenLimits, ListenRouter};
use std::collections::HashMap;
use uuid::Uuid;

/// The drop counter for one limit and action, read off `metrics()`.
fn drop_hits(limit: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"drop\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// One NPC line past the listen's text bound, through the real chat door.
///
/// `LISTEN_TEXT_BYTES + 1` one-byte characters are past the viewer's cut
/// trigger, `ChatModule.DeliverChatToAvatars` keeping 1000 past 1100
/// UTF-16 code units (260–261), and past `script.listen-text-bytes`'s
/// 3072 — the densest line `llRegionSay`'s `CapCharacters` leaves — so
/// `ListenManager::deliver_chat` drops the line before its filters. The
/// drop leaves exactly one readout, and the line reaches no listen.
#[test]
fn the_npc_chat_drop_leaves_exactly_one_readout() {
    let npc = Uuid::from_u128(63113);
    let viewer = Uuid::from_u128(63114);
    let host = Uuid::from_u128(63103);
    let item = Uuid::from_u128(63102);
    let listener = ChatListener::seat(viewer, "Test User");
    let places = HashMap::from([(npc, [0.0; 3]), (viewer, [0.0; 3]), (host, [0.0; 3])]);
    let mut router = ListenRouter::new(ListenLimits::default());
    assert_ne!(
        router.add(item, host, 0, "", Uuid::nil(), ""),
        -1,
        "the listen is registered"
    );
    let chat = NpcChat {
        channel: 0,
        message: "c".repeat(ferroan_scripting::LISTEN_TEXT_BYTES + 1),
        kind: NpcChatKind::Shout,
        name: "Speaker Npc".to_owned(),
        agent: npc,
        position: [0.0; 3],
    };

    let before = drop_hits("script.listen-text-bytes");
    deliver_npc_chat(&listener.audience(), &places, &mut router, &chat);

    assert!(
        router.take(item).is_none(),
        "the line is past the text bound and reaches no listen"
    );
    let after = drop_hits("script.listen-text-bytes");
    assert_eq!(
        after.saturating_sub(before),
        1,
        "the drop left {} readouts, not one",
        after.saturating_sub(before)
    );
}
