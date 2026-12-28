// Copyright (c) 2026 Ferroan contributors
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
//! - `moves` — 200 ms after each of the three pose writes: [`MOVE_SLEEP_MS`].
//! - `link` — 50 ms when a receiver's event queue is 80% or more full:
//!   [`LINK_BACK_PRESSURE_SLEEP_MS`].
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
//! and the pin's `ScriptSleep` (`LSLSystemAPI.cs` 241-252) assigns
//! `NextWakeup` and sets `RunState.Sleeping` rather than adding: the last
//! assignment on the path taken is the wake the recording reads, and a delay
//! of zero or less leaves the script alone (243). Every number here is that
//! assignment, and `0` is the pin's no-sleep.

/// `ChatSleep` (`LSLSystemAPI.cs` 257-261 at Pin10): the 15 ms `ScriptSleep`
/// a chat call runs under `[InWorldz.Phlox] ChatThrottle`. The pin's own words
/// for the switch name the six calls it follows — `llSay`, `llShout`,
/// `llWhisper`, `llRegionSay`, `llRegionSayTo` and `llOwnerSay`
/// (`PhloxEngine.cs` 184-185) — and `ScriptShoutError` reaches the same helper
/// after its shout (269-272), which is the pause the notecard miss shouts and
/// the HTTP refusals already carry.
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
/// `[InWorldz.Phlox] LinkMessageThrottle` (`PhloxEngine.cs` 190-191, 307).
/// The walk stops at the first receiver that is low (`return` inside the
/// loop, 318), so a call with two low receivers leaves one 50 ms and not one
/// hundred.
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
/// `Some(50)` at the first receiver whose queue is 20% or more full, and
/// `None` when every receiver has more free than that or the engine publishes
/// no depth for any of them. `queued` is one receiver's published depth — the
/// count the script thread published at its drive's start, or `None` for an
/// item the thread holds no session for.
pub fn link_back_pressure_sleep(mut queued: impl Iterator<Item = Option<usize>>) -> Option<u32> {
    queued
        .any(|depth| event_queue_free_space(depth) <= LINK_LOW_SPACE_THRESHOLD)
        .then_some(LINK_BACK_PRESSURE_SLEEP_MS)
}
