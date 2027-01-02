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
//!
//! Q836 (P4.F3.3a) moved the match onto the frame thread, so the line is
//! measured through the region's own NPC door and not through
//! `ferroan_client::deliver_npc_chat`, which now serves the viewers only.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scene::TerrainFrame;
use ferroan_scene::npc::{NpcAppearance, NpcChatVerdict, NpcCreate};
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

/// One NPC line past the listen's text bound, through the region's own door.
///
/// `LISTEN_TEXT_BYTES + 1` one-byte characters are past the viewer's cut
/// trigger, `ChatModule.DeliverChatToAvatars` keeping 1000 past 1100
/// UTF-16 code units (260–261), and past `script.listen-text-bytes`'s
/// 3072 — the densest line `llRegionSay`'s `CapCharacters` leaves — but under
/// `region.npc-chat-bytes`'s 4096, so the door admits the line and
/// `ListenManager::deliver_chat` drops it before its filters. The drop leaves
/// exactly one readout.
#[test]
fn the_npc_chat_drop_leaves_exactly_one_readout() {
    let npc = Uuid::from_u128(63113);
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    frame
        .create_npc(NpcCreate {
            agent_id: Some(npc),
            first_name: "Speaker".to_owned(),
            last_name: "Npc".to_owned(),
            position: [128.0, 128.0, 25.0],
            owner: Uuid::from_u128(63114),
            sense_as_agent: true,
            group_title: "- NPC -".to_owned(),
            group_id: Uuid::from_u128(63115),
            appearance: NpcAppearance {
                outfit: Default::default(),
                visual_params: vec![9, 8, 7],
                texture: vec![6, 5],
                height: 1.85,
                hover: 0.25,
            },
        })
        .expect("the create is admitted")
        .blocking_wait()
        .expect("the create answers")
        .expect("the npc is held");

    let chat = "c".repeat(ferroan_scripting::LISTEN_TEXT_BYTES + 1);
    let before = drop_hits("script.listen-text-bytes");
    let verdict = frame
        .npc_shout(npc, 0, &chat)
        .expect("the door answers")
        .blocking_wait()
        .expect("the door replies");
    let after = drop_hits("script.listen-text-bytes");

    assert!(
        matches!(verdict, NpcChatVerdict::Raised(_)),
        "the door answered {:?}, so the line never reached the store",
        verdict
    );
    assert_eq!(
        after.saturating_sub(before),
        1,
        "the drop left {} readouts, not one",
        after.saturating_sub(before)
    );
}
