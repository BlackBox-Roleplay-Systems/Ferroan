// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite PhloxExecutionScheduler.cs 1–29. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/VM/RuntimeState.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and licenses/Phlox.txt.
// Modified 2026 by Legion Builds. This file was changed: it keeps the admission
// rules and adds a FIFO take and a retention cap. It is not the VM.
//
// Ported to Rust for Ferroan from
//   Source/InWorldz.Phlox/VM/RuntimeState.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: GPL-3.0-or-later

//! One script's event queue.
//!
//! Each queued event carries the detect array it posts: Phlox's `PostedEvent`
//! holds its `DetectVariables[]` beside the kind (`PostedEvent.cs` 22), the
//! posting attaches the records when it posts the event (`PhloxEngine.cs`
//! 1790) and the getters read them from the running event (`LSLSystemAPI.cs`
//! 5198), so in Ferroan too the array rides the queued event and survives the
//! push and the pop (P4.5). A touch carries its one record; a link message
//! the empty array.
//!
//! Phlox drops an ordinary event once the queue holds
//! [`EVENT_QUEUE_DEPTH`] events, and drops another script's answer once it
//! holds [`OTHER_ANSWER_LIMIT`]. `on_rez`, `state_entry`, `state_exit` and
//! `timer` stay queued past the depth. The scheduler's pre-check is what
//! drops the other-script answer at half the depth; `QueueEvent` alone would
//! still take it until the depth. `pop` takes the oldest event, which is how
//! that queue runs. Pin9 `QueueEvent` (`RuntimeState.cs` 481) does not cap
//! those four kinds. This queue still accepts them past 64, and it refuses
//! every further post once [`EVENT_RETAIN`] events are waiting, so a producer
//! that never takes cannot grow the vector. `llMinEventDelay` is a later row.

use std::collections::VecDeque;

use crate::detect::DetectVars;

use ferroan_diag::{
    Kind, SCRIPT_EVENT_QUEUE, SCRIPT_EVENT_RETAIN, SCRIPT_OTHER_ANSWER, drop_bound,
};

/// Events one script will still queue. Phlox `MAX_EVENT_QUEUE_DEPTH`.
pub const EVENT_QUEUE_DEPTH: usize = 64;

/// Another script's answer is queued only while the depth is under this.
/// Phlox `OTHER_ANSWER_LIMIT`, half the depth.
pub const OTHER_ANSWER_LIMIT: usize = EVENT_QUEUE_DEPTH / 2;

/// Events the queue will hold, including the four kinds that pass the depth.
///
/// Pin9 has no such cap. This is the resource bound.
pub const EVENT_RETAIN: usize = 256;

/// The kind of one posted event: what the admission rules act on. The event
/// itself is a [`PostedEvent`], the kind beside the detect array it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Posted {
    /// Anything that is not an overflow event or another script's answer.
    Ordinary,
    /// `on_rez`. Stays queued past the depth.
    OnRez,
    /// `state_entry`. Stays queued past the depth.
    StateEntry,
    /// `state_exit`. Stays queued past the depth.
    StateExit,
    /// `timer`. Stays queued past the depth.
    Timer,
    /// A dataserver answer that belongs to another script.
    OtherAnswer,
}

impl Posted {
    fn overflows(self) -> bool {
        matches!(
            self,
            Self::OnRez | Self::StateEntry | Self::StateExit | Self::Timer
        )
    }

    fn other_answer(self) -> bool {
        matches!(self, Self::OtherAnswer)
    }
}

/// One queued event: the kind the admission rules act on and the detect array
/// the event carries. Phlox's `PostedEvent` holds its `DetectVariables[]`
/// beside the kind (`PostedEvent.cs` 22): the posting attaches the records
/// when it posts the event (`PhloxEngine.cs` 1790) and the getters read them
/// from the running event (`LSLSystemAPI.cs` 5198), so in Ferroan the array
/// travels with the queued event and survives the push and the pop. A touch
/// carries its one record; a link message the empty array (P4.5).
#[derive(Clone, Debug, PartialEq)]
pub struct PostedEvent {
    kind: Posted,
    detect: DetectVars,
}

impl PostedEvent {
    /// An event of `kind` carrying no detect records: the empty array a link
    /// message posts (`ConvertDetectParams` of null, `PhloxEngine.cs` 2479).
    pub fn new(kind: Posted) -> Self {
        Self {
            kind,
            detect: DetectVars::empty(),
        }
    }

    /// An event of `kind` carrying `detect`, the records the event posts.
    pub fn with_detect(kind: Posted, detect: DetectVars) -> Self {
        Self { kind, detect }
    }

    /// The event's kind.
    pub fn kind(&self) -> Posted {
        self.kind
    }

    /// The detect array the event carries.
    pub fn detect(&self) -> &DetectVars {
        &self.detect
    }
}

/// The events still waiting for one script, in arrival order.
#[derive(Debug, Default)]
pub struct EventQueue {
    items: VecDeque<PostedEvent>,
}

impl EventQueue {
    /// An empty queue.
    pub fn new() -> Self {
        Self {
            items: VecDeque::new(),
        }
    }

    /// How many events are waiting.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No event is waiting.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Take the oldest event. The next ordinary post can use that room.
    pub fn pop(&mut self) -> Option<PostedEvent> {
        self.items.pop_front()
    }

    /// Queue `event`. False when Phlox would drop it, or when the queue
    /// already holds [`EVENT_RETAIN`] events.
    pub fn push(&mut self, event: PostedEvent) -> bool {
        let depth = u64::try_from(self.items.len()).unwrap_or(u64::MAX);
        let retain = u64::try_from(EVENT_RETAIN).unwrap_or(u64::MAX);
        if depth >= retain {
            drop_bound(
                SCRIPT_EVENT_RETAIN,
                Kind::Hard,
                retain,
                depth.saturating_add(1),
                "script event",
            );
            return false;
        }
        if event.kind().other_answer()
            && depth >= u64::try_from(OTHER_ANSWER_LIMIT).unwrap_or(u64::MAX)
        {
            drop_bound(
                SCRIPT_OTHER_ANSWER,
                Kind::Hard,
                u64::try_from(OTHER_ANSWER_LIMIT).unwrap_or(u64::MAX),
                depth.saturating_add(1),
                "script event",
            );
            return false;
        }
        if depth >= u64::try_from(EVENT_QUEUE_DEPTH).unwrap_or(u64::MAX)
            && !event.kind().overflows()
        {
            drop_bound(
                SCRIPT_EVENT_QUEUE,
                Kind::Hard,
                u64::try_from(EVENT_QUEUE_DEPTH).unwrap_or(u64::MAX),
                depth.saturating_add(1),
                "script event",
            );
            return false;
        }
        self.items.push_back(event);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::{DetectRecord, DetectVars};

    #[test]
    fn the_queue_matches_the_pin_extract() {
        let text = include_str!("../../../fixtures/script-events/queue.txt");
        let digest = include_str!("../../../fixtures/script-events/queue.sha256");
        assert_eq!(sha256(text.as_bytes()), digest.trim());
        let parsed = parse(text);
        assert_eq!(parsed.depth, EVENT_QUEUE_DEPTH);
        assert_eq!(parsed.other, OTHER_ANSWER_LIMIT);
        assert_eq!(
            parsed.overflow,
            vec!["ON_REZ", "STATE_ENTRY", "STATE_EXIT", "TIMER"]
        );
        assert!(text.contains("EventQueue.Count < MAX_EVENT_QUEUE_SIZE || AllowOverflow"));
        assert!(text.contains("queueDepth >= MAX_EVENT_QUEUE_DEPTH && !OverflowsQueueLimit"));

        // Source-derived from those two pin conditions, not from a second model.
        let mut queue = EventQueue::new();
        for _ in 0..parsed.depth {
            assert!(queue.push(PostedEvent::new(Posted::Ordinary)));
        }
        assert!(!queue.push(PostedEvent::new(Posted::Ordinary)));
        for event in [
            Posted::OnRez,
            Posted::StateEntry,
            Posted::StateExit,
            Posted::Timer,
        ] {
            assert!(queue.push(PostedEvent::new(event)));
        }
        assert!(!queue.push(PostedEvent::new(Posted::Ordinary)));
        assert_eq!(queue.len(), parsed.depth + 4);

        let mut other = EventQueue::new();
        for _ in 0..parsed.other {
            assert!(other.push(PostedEvent::new(Posted::OtherAnswer)));
        }
        assert!(!other.push(PostedEvent::new(Posted::OtherAnswer)));
        assert_eq!(other.len(), parsed.other);
    }

    #[test]
    fn a_take_admits_the_next_ordinary_event() {
        let mut queue = EventQueue::new();
        for _ in 0..EVENT_QUEUE_DEPTH {
            assert!(queue.push(PostedEvent::new(Posted::Ordinary)));
        }
        assert!(!queue.push(PostedEvent::new(Posted::Ordinary)));
        assert_eq!(queue.pop(), Some(PostedEvent::new(Posted::Ordinary)));
        assert!(queue.push(PostedEvent::new(Posted::Ordinary)));
        assert_eq!(queue.len(), EVENT_QUEUE_DEPTH);
    }

    #[test]
    fn exceptional_posts_stop_at_the_retention_cap() {
        let mut queue = EventQueue::new();
        for _ in 0..EVENT_QUEUE_DEPTH {
            assert!(queue.push(PostedEvent::new(Posted::Ordinary)));
        }
        assert!(queue.push(PostedEvent::new(Posted::Timer)));
        while queue.len() < EVENT_RETAIN {
            assert!(queue.push(PostedEvent::new(Posted::OnRez)));
        }
        assert_eq!(queue.len(), EVENT_RETAIN);
        assert!(!queue.push(PostedEvent::new(Posted::Timer)));
        assert!(!queue.push(PostedEvent::new(Posted::StateEntry)));
        assert!(queue.pop().is_some());
        assert!(queue.push(PostedEvent::new(Posted::Timer)));
    }

    /// P4.5 (Q239): the detect array rides the queued event, as
    /// `PostedEvent.DetectVars` does in Phlox, and comes out with the event
    /// it was posted with, in arrival order: each event keeps its own array,
    /// and an event posted without one carries the empty array.
    #[test]
    fn the_queue_carries_each_events_detect_array() {
        let record = |link: i32| DetectRecord {
            link_number: link,
            ..DetectRecord::default()
        };
        let mut queue = EventQueue::new();
        assert!(queue.push(PostedEvent::with_detect(
            Posted::Ordinary,
            DetectVars::one(record(7)),
        )));
        assert!(queue.push(PostedEvent::with_detect(
            Posted::Ordinary,
            DetectVars::one(record(9)),
        )));
        assert!(queue.push(PostedEvent::new(Posted::Ordinary)));

        let first = queue.pop().expect("the first event is queued");
        assert_eq!(first.kind(), Posted::Ordinary);
        assert_eq!(first.detect().get(0).map(|r| r.link_number), Some(7));
        let second = queue.pop().expect("the second event is queued");
        assert_eq!(second.kind(), Posted::Ordinary);
        assert_eq!(second.detect().get(0).map(|r| r.link_number), Some(9));
        let third = queue.pop().expect("the third event is queued");
        assert!(third.detect().is_empty());
        assert!(queue.pop().is_none());
    }

    /// P4.2's flood against the Phlox recording (P4.19, `tools/script-oracle`).
    /// A real Phlox engine took 70 posts while its script slept in
    /// `state_entry`: touch_start mixed with timer and on_rez. Each post is
    /// replayed here in the same order; each must be kept or dropped as Phlox
    /// did, and the queue left behind must be the one Phlox left.
    #[test]
    fn the_flood_matches_the_phlox_recording() {
        let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
        let text = include_str!("../../../fixtures/script-oracle/flood.txt");
        let detect = include_str!("../../../fixtures/script-oracle/detect.txt");
        let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
        let script = include_str!("../../../fixtures/script-oracle/flood.lsl");
        assert_eq!(
            sha256(format!("{defaults}{text}{detect}").as_bytes()),
            digest.trim()
        );
        let kind = |name: &str| match name {
            "TOUCH_START" => Posted::Ordinary,
            "TIMER" => Posted::Timer,
            "ON_REZ" => Posted::OnRez,
            other => panic!("the flood posts no {other}"),
        };
        let mut queue = EventQueue::new();
        let mut posts = Vec::new();
        let mut kept = Vec::new();
        let mut counts = (None, None, None);
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin" | "engine", _] => {}
                ["script", hash] => assert_eq!(*hash, sha256(script.as_bytes())),
                ["busy", state] => assert_eq!(*state, "Sleeping"),
                ["post", index, name, outcome] => {
                    let index: usize = index.parse().unwrap();
                    assert_eq!(index, posts.len() + 1);
                    let accepted = queue.push(PostedEvent::new(kind(name)));
                    assert_eq!(
                        accepted,
                        *outcome == "queued",
                        "post {index} {name}: Phlox {outcome}"
                    );
                    posts.push(kind(name));
                }
                ["posted", n] => counts.0 = Some(n.parse::<usize>().unwrap()),
                ["dropped", n] => counts.1 = Some(n.parse::<usize>().unwrap()),
                ["queued", n] => counts.2 = Some(n.parse::<usize>().unwrap()),
                ["queue", index, name] => {
                    let index: usize = index.parse().unwrap();
                    assert_eq!(posts[index - 1], kind(name));
                    kept.push(kind(name));
                }
                _ => panic!("unknown line in flood.txt: {line}"),
            }
        }
        assert_eq!(posts.len(), 70);
        assert_eq!(counts.0, Some(posts.len()));
        assert_eq!(counts.2, Some(kept.len()));
        assert_eq!(counts.1, Some(posts.len() - kept.len()));
        assert!(kept.len() > EVENT_QUEUE_DEPTH, "the flood passes the depth");
        let mut left = Vec::new();
        while let Some(event) = queue.pop() {
            left.push(event.kind());
        }
        assert_eq!(left, kept);
    }

    struct Fixture {
        depth: usize,
        other: usize,
        overflow: Vec<String>,
    }

    fn parse(text: &str) -> Fixture {
        let mut depth = None;
        let mut other = None;
        let mut overflow = None;
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("depth") => depth = parts.next().and_then(|s| s.parse().ok()),
                Some("other") => other = parts.next().and_then(|s| s.parse().ok()),
                Some("overflow") => {
                    overflow = Some(parts.map(str::to_owned).collect());
                }
                _ => {}
            }
        }
        Fixture {
            depth: depth.expect("depth"),
            other: other.expect("other"),
            overflow: overflow.expect("overflow"),
        }
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
