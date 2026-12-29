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
// Cite PhloxEngine.cs 1–29 and LSLSystemAPI.cs 1–7 and 9–37. The full Halcyon
// terms are also in licenses/Halcyon.txt.
//
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/VM/RuntimeState.cs, commit
// e805a56). Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and
// licenses/Phlox.txt. Modified 2026 by Legion Builds. This file was changed: it
// reads one constant's value from that file and holds no VM, no event queue and
// no admission rules.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (`GetEventQueueFreeSpacePercentage` 231–243: the null script's `1.0f`,
//      the cap's `0.0f` at 241 and `1 - queued / MAX_EVENT_QUEUE_SIZE` at 242;
//      the `ChatThrottle` and `LinkMessageThrottle` switch names 184–185 and
//      190–191)
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (`ScriptSleep` 241–250 with its null-script and non-positive returns at
//      243, `ChatSleep` 257–261, `ScriptShoutError` 269–273,
//      `LinkMessageBackPressure` 305–323 with `LOW_SPACE_THRESHOLD` 313,
//      `LOW_SPACE_DELAY` 314, the `<=` comparison 317 and the first-low
//      `return` 320)
//   Source/InWorldz.Phlox/VM/RuntimeState.cs
//     (`MAX_EVENT_QUEUE_SIZE` 23, the 64 the free space divides by and clamps
//      at)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The function sleeps the P4.19o recording carries, gathered: one place for
//! the numbers, so a section's wake and the code that writes it cannot drift
//! apart.
//!
//! `fixtures/script-oracle/sleeps.txt` is the pin's own engine at
//! `7dbaf74dd6` running the scripts of `sleeps.lsl` on a frozen engine clock
//! with the shipped anti-abuse defaults — every throttle on and
//! `NotecardPause = sl` — and recording the sleep each function left beside
//! the run state behind it. Ten sections. This module holds the three the row
//! implements and names where the other seven are written, so the index below
//! carries no copy of a number that has a home of its own:
//!
//! - `say` — 15 ms under `ChatThrottle`, none with it off: [`CHAT_SLEEP_MS`].
//!   Carried on the five calls the scene answers and on `llSay`, the sixth the
//!   switch names, which the native binding serves rather than the scene:
//!   `executor.cpp`'s `ll_start_say` writes the pause at the call, after it has
//!   packed the line into the drive's outbox, under the shim's own
//!   `t_chat_throttle`. The section's `say` pair has a run on both sides of the
//!   switch. `docs/found/Q275.md` records the shape and the one divergence.
//! - `moves` — 200 ms after each of the three pose writes: [`MOVE_SLEEP_MS`].
//! - `link` — 50 ms when a receiver's event queue has 20% or less free, the
//!   first depth at 52 of the 64: [`LINK_BACK_PRESSURE_SLEEP_MS`].
//! - `email` — `ferroan_scripting::service::EMAIL_SLEEP_MS`, carried on the
//!   lane's outcome.
//! - `im` — the two seconds `crates/ferroan-scripting/src/bindings/
//!   instant_message.cpp` adds to the script's sleep after the call.
//! - `notecard` — `notecard.rs`'s `NOTECARD_SL_DELAY_MS`, the shipped `sl`
//!   preset both answers take.
//! - `storm` — `thread.rs`'s `RESET_THROTTLE_SLEEP_MS` past the fifth reset of
//!   a second.
//! - `http-capped` — `http_request.rs`'s `HTTP_CAPPED_DELAY_MS`, under
//!   `HttpInFlightThrottle`.
//! - `http-pressure` — `frame.rs`'s `queue_pressure_sleep`, the scaling sleep
//!   the recording's three figures measure.
//! - `http-refusals` — the outbound filter's second and the chat throttle's
//!   [`CHAT_SLEEP_MS`], both carried on the answer `frame.rs`'s filter handler
//!   gives.
//!
//! The first three are this row's. Each was booked to P4.23 by the row that
//! carried its call — `scene_position.rs` for the poses,
//! `frame/scene_link_object_message.rs` for the link message, and Q364's
//! `scene_chat` for the three typed chats — and each is written here rather
//! than beside its handler, so one file holds every sleep the row adds and the
//! recording's ten sections read against one place.
//!
//! A sleep the engine writes is a millisecond count the script's wake carries,
//! and the pin's `ScriptSleep` (`LSLSystemAPI.cs` 241-250) assigns
//! `NextWakeup` and sets `RunState.Sleeping` rather than adding: the last
//! assignment on the path taken is the wake the recording reads, and a delay
//! of zero or less leaves the script alone (243). Every number here is that
//! assignment, and `0` is the pin's no-sleep. One place adds instead: the
//! native `llSay` adds its 15 ms to the sleep the script already carries, so a
//! say landing during a longer pause keeps the longer, where the pin's
//! assignment would move the deadline backwards. `docs/found/Q275.md` records
//! that divergence and why it is kept.
//!
//! All three are witnessed. `frame/tests/sleeps_run.rs` drives the recording's
//! `moves` section whole, the `say` section's own script on both sides of the
//! switch, and the `owner-say` pair of that section on the
//! frame's injected clock, and reads the back-pressure through the handler's own
//! depth read on the `link` section's two figures — filling the receiver with the
//! section's sixty-three real event posts and reading the published figure back,
//! so no number on the test side is the depth the run is about to measure. The
//! test at the foot of this file holds the number's arithmetic beside that run:
//! it reads the section's own two drives off `sleeps.txt` rather than off a
//! literal, and walks the threshold's edges, the cap and the walk's one sleep per
//! call.
//!
//! The origin of these numbers, the two licences this file carries and the two
//! pin forms it reads without porting are recorded in
//! `notice/q275-crates-ferroan-scene-src-sleeps.md`.

/// `ChatSleep` (`LSLSystemAPI.cs` 257-261 at Pin10): the 15 ms `ScriptSleep`
/// a chat call runs under `[InWorldz.Phlox] ChatThrottle`. The pin's own words
/// for the switch name the six calls it follows — `llSay`, `llShout`,
/// `llWhisper`, `llRegionSay`, `llRegionSayTo` and `llOwnerSay`
/// (`PhloxEngine.cs` 184-185) — and `ScriptShoutError` reaches the same helper
/// after its shout (269-272), which is the pause the notecard miss shouts and
/// the HTTP refusals already carry. The bare `ShoutError` is the same line on
/// `DEBUG_CHANNEL` and **no** `ChatSleep` (658-662), so the wrapper and the
/// bare form are the whole of the difference between a diagnostic that ends a
/// handler and one that parks it: a refusal the pin raises through the bare
/// form — `llAdjustDamage`'s, 20148 — leaves the script's next line to run at
/// once, and the shim's two emitters are named for the two.
///
/// The same divide rides a deferred scene answer, which reaches neither emitter:
/// `scene_answer_pause` holds the shim's plain flag off around its own protected
/// call (`crates/ferroan-scripting/src/executor.cpp` 3593-3597), the guard
/// sitting in the caller and not in `scene_pause_entry` (3530-3558) because the
/// VM's `setjmp` is inside `lua_pcall`: a guard in the entry's frame is one the
/// jump over on a refusal leaves without running its destructor, so
/// `t_plain_shout` would stay raised past the refusal and only
/// `drive_region_start`'s clear at the next drive's entry (13494) would put it
/// down, too late for the drive that was refused in. The answer's own
/// `sleep_ms` is the whole pause and the frame writes [`chat_sleep`] of the
/// region's switch where the pin raises one of its three wrappers — `LSLError`,
/// `NotImplemented` and `Deprecated` (277-279) — and `0` where it raises the
/// bare form. The wrapper is the criterion and not the diagnostic's text, and
/// the literal search for the three prefixes those wrappers raise is a **lower
/// bound** on the family and not the family: it returns eleven shout texts in
/// the crate's non-test files, and one of the five this entry moves —
/// `frame.rs` 29709, whose shout is `No item named '{name}'` — carries none
/// of the three, so no search over texts returns it. All eleven answer with
/// a pause; the eight this entry does not move answer with one the tree already
/// wrote — `line_miss_sleep` of `notecard.rs` 1222-1224 for the four vehicle
/// refusals, the switch read inline at `frame.rs` 30231 and
/// `scene_bot_identity.rs` 336, and the media row's own
/// `PARCEL_MEDIA_SLEEP_MS` of 2 s at `scene_parcel_media_music.rs` 734 and
/// 812. The census behind that reading counts all 47 diagnostic sites, the
/// 42 that carry no sleep of their own once the guard is in, and the wrapper
/// family it must not starve — read site by site against the pin, whose
/// `LSLSystemAPI.cs` carries 85 raise sites of its own, and not by search —
/// at `docs/decisions/D-Q275-a-deferred-scene-shout-owns-its-own-pause.md`.
pub const CHAT_SLEEP_MS: u32 = 15;

/// The pause a chat call leaves with `[InWorldz.Phlox] ChatThrottle` off:
/// none, which is exactly the behaviour without the switch — the pin's
/// `ChatSleep` tests the switch and answers without sleeping (`LSLSystemAPI.cs`
/// 259 at Pin10). The recording carries the control beside the sleep
/// (`say-off wake none`, `say-off state Waiting`).
pub fn chat_sleep(chat_throttle: bool) -> u32 {
    if chat_throttle { CHAT_SLEEP_MS } else { 0 }
}

/// `ScriptSleep(200)` — SL's 0.2 s — after each of the three pose writes:
/// `llSetPos` (`LSLSystemAPI.cs` 1988-1993 at Pin10), `llSetRot`
/// (2006-2018) and `llSetLocalRot` (2020-2025). The pause follows the write
/// on every path that reaches it, an object in transit included — the pin runs
/// it after `SetPrimLocalPos` returns and outside `llSetRot`'s `inTransit`
/// test — and no path before it: the null host, the deleted group and a part
/// the region no longer holds all return first and sleep nothing. The
/// recording's three figures are the row's (`moves`).
pub const MOVE_SLEEP_MS: u32 = 200;

/// `LinkMessageBackPressure` (`LSLSystemAPI.cs` 305-323 at Pin10): the 50 ms
/// a linked message leaves when any receiving script's event queue has 20% or
/// less free — 52 or more of the 64 queued — under
/// `[InWorldz.Phlox] LinkMessageThrottle` (`PhloxEngine.cs` 190-191,
/// `LSLSystemAPI.cs` 312). The walk stops at the first receiver that is low
/// (`return` inside the loop, 320), so a call with two low receivers leaves one
/// 50 ms and not one hundred.
pub const LINK_BACK_PRESSURE_SLEEP_MS: u32 = 50;

/// The pin's `LOW_SPACE_THRESHOLD` (313): the free-space fraction the link
/// back-pressure compares against, `<=` and not `<` (317).
const LINK_LOW_SPACE_THRESHOLD: f32 = 0.2;

/// The scheduler's event-queue cap, `RuntimeState.MAX_EVENT_QUEUE_SIZE`, the
/// figure `GetEventQueueFreeSpacePercentage` divides by and clamps at
/// (`PhloxEngine.cs` 240-242 at Pin10). `frame.rs`'s `queue_pressure_sleep`
/// carries the same figure for the HTTP path's own reading of it.
const MAX_EVENT_QUEUE_SIZE: usize = 64;

/// The free-space fraction `PhloxEngine.GetEventQueueFreeSpacePercentage`
/// answers for one script's event queue (`PhloxEngine.cs` 235-243 at Pin10):
/// `1.0` for a script the engine does not run — the reading for an item with
/// no published depth, which is the pin's answer for a YEngine script and for
/// one the region does not hold — `0.0` at the cap or past it, and
/// `1 - queued / 64` between.
fn event_queue_free_space(queued: Option<usize>) -> f32 {
    match queued {
        None => 1.0,
        Some(depth) if depth >= MAX_EVENT_QUEUE_SIZE => 0.0,
        Some(depth) => 1.0 - depth as f32 / MAX_EVENT_QUEUE_SIZE as f32,
    }
}

/// The link back-pressure's sleep for a call's receivers, in the pin's order:
/// `Some(50)` at the first receiver whose queue has 20% or less free — the
/// first depth at 52 of the 64 — and `None` when every receiver has more free
/// than that or the engine publishes no depth for any of them. `queued` is one
/// receiver's published depth: the count the script thread publishes as its
/// event queues move — at a drive's start, and again as each post lands, so a
/// receiver asleep across the posts a sender is about to read is read at the
/// queue they left it and not at the one it had when it last ran — or `None` for
/// an item the thread holds no session for.
pub fn link_back_pressure_sleep(mut queued: impl Iterator<Item = Option<usize>>) -> Option<u32> {
    queued
        .any(|depth| event_queue_free_space(depth) <= LINK_LOW_SPACE_THRESHOLD)
        .then_some(LINK_BACK_PRESSURE_SLEEP_MS)
}

#[cfg(test)]
mod tests {
    use super::{LINK_BACK_PRESSURE_SLEEP_MS, MAX_EVENT_QUEUE_SIZE, link_back_pressure_sleep};

    /// The recording the row's numbers come from: the same file
    /// `crates/ferroan-scripting/src/sleeps.rs` reads against the row and
    /// `frame/tests/sleeps_run.rs` drives.
    const SLEEPS_TXT: &str = include_str!("../../../fixtures/script-oracle/sleeps.txt");

    /// The recording's `link` section, line by line and in the file's order.
    fn link_lines() -> Vec<&'static str> {
        let mut inside = false;
        let mut out: Vec<&'static str> = Vec::new();
        for line in SLEEPS_TXT.lines() {
            match line.strip_prefix("section ") {
                Some(name) => inside = name == "link",
                None if inside => out.push(line),
                None => {}
            }
        }
        out
    }

    /// What a line of the section carries after its own prefix.
    fn recorded(lines: &[&'static str], prefix: &str) -> &'static str {
        lines
            .iter()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("the section carries no line starting {prefix:?}"))
            .trim()
    }

    /// One drive's recorded wake: `none`, or the milliseconds beside it.
    fn wake(lines: &[&'static str], prefix: &str) -> Option<u32> {
        match recorded(lines, prefix) {
            "none" => None,
            figure => Some(figure.parse().unwrap_or_else(|error| {
                panic!("the recording's wake is not a count of milliseconds: {error}")
            })),
        }
    }

    /// The walk answers the recording's two drives: the control before the
    /// section queues anything, and the drive beside the sixty-three it queues
    /// after. Both figures are the recording's, read off the file.
    #[test]
    fn the_back_pressure_answers_the_recording_s_two_drives() {
        let lines = link_lines();
        let queued = recorded(&lines, "receiver-queue ")
            .parse()
            .unwrap_or_else(|error| panic!("the section's depth is not a count: {error}"));

        // The control is the reading for a receiver the thread holds no session
        // for, which an empty queue is not — it answers `Some(0)` and the same
        // `1.0` — and the pressed drive is the depth the section leaves it with.
        assert_eq!(
            link_back_pressure_sleep([None].into_iter()),
            wake(&lines, "drive 1 wake ")
        );
        assert_eq!(
            link_back_pressure_sleep([Some(queued)].into_iter()),
            wake(&lines, "drive 2 wake ")
        );
        // The two drives are not the same answer, or the control witnesses
        // nothing.
        assert_ne!(
            link_back_pressure_sleep([None].into_iter()),
            link_back_pressure_sleep([Some(queued)].into_iter())
        );
    }

    /// The threshold's edges, the cap and the walk's one sleep per call. The
    /// pin compares the free space with `<=` and returns at the first receiver
    /// that is low (`LSLSystemAPI.cs` 317-320 at Pin10), and the crossing is
    /// `64 * (1 - 0.2) = 51.2` queued: 51 is the depth above the threshold and
    /// 52 the first at or below it, while a depth at or past the cap has no
    /// free space at all and answers the sleep.
    #[test]
    fn the_back_pressure_walks_the_threshold_and_leaves_one_sleep() {
        assert_eq!(link_back_pressure_sleep([Some(0)].into_iter()), None);
        assert_eq!(link_back_pressure_sleep([Some(51)].into_iter()), None);
        assert_eq!(
            link_back_pressure_sleep([Some(52)].into_iter()),
            Some(LINK_BACK_PRESSURE_SLEEP_MS)
        );
        assert_eq!(
            link_back_pressure_sleep([Some(MAX_EVENT_QUEUE_SIZE)].into_iter()),
            Some(LINK_BACK_PRESSURE_SLEEP_MS)
        );
        assert_eq!(
            link_back_pressure_sleep([Some(usize::MAX)].into_iter()),
            Some(LINK_BACK_PRESSURE_SLEEP_MS)
        );
        // Two low receivers leave the pin's one sleep and not two, its `return`
        // inside the loop ending the walk at the first.
        assert_eq!(
            link_back_pressure_sleep([Some(63), Some(63)].into_iter()),
            Some(LINK_BACK_PRESSURE_SLEEP_MS)
        );
    }
}
