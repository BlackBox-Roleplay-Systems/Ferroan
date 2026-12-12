// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The script-time state behind the Time row's three script functions
//! (Q510, P4.G12.13): the per-session run-time marks the frame answers
//! `llGetTime`, `llResetTime` and `llGetAndResetTime` from, and the clock
//! they are measured on.
//!
//! The pin keeps each script's run time in its `RuntimeState`, on the
//! engine's one tick source (`RuntimeState.cs` 284-302 and 565-569 at
//! Pin10 7dbaf74dd6): `TotalRuntime` is `OtherRuntime +
//! ((Clock.GetLongTickCount() - StartTimeOnSimulator) / 1000.0f)`, and
//! `ResetRuntime` sets `OtherRuntime` to 0 and `StartTimeOnSimulator` to
//! the clock's reading now. A fresh script's state is built with the
//! start reading (`RuntimeState.cs` 403's `Reset()` in the constructor),
//! so the first read is exactly 0 on a clock that has not moved.
//!
//! The marks live here, in state both the script thread and the region
//! frame reach, because a scene call is answered by the frame while the
//! script thread that owns the session is blocked inside it (D181): the
//! frame cannot ask the thread for its state during the answer, so the
//! thread publishes the marks and the frame computes the answer from
//! them. The clock basis is shared for the same reason — the frame reads
//! the same frozen cell `ScriptThread::set_region_clock` writes (the pin's
//! `Clock.SetSourceForTesting`, the seam the recording freezes) and the
//! same epoch the thread's monotonic readings use, so a frozen recording
//! reads exactly and a live region reads the thread's own clock.
//!
//! The map is bounded by the session bounds it mirrors: a mark goes in
//! where a session is admitted and comes out where the session comes out,
//! so it holds no more entries than the thread holds sessions, and those
//! are what `script.region-held` and `script.rezzed` bound
//! (docs/LIMITS.md). The map carries no bound of its own and adds no
//! limit id.
//!
//! The retiring paths, named, because the claim above is only as good as
//! the list and "the derez" is not on it. A held (`SessionId::Item`) mark
//! is published at the region start's admission (`thread.rs` 3355) and
//! retired on every path that drops the session: the start's lane fault
//! (3412) and its first-drive fault (3478), a held drive's lane fault
//! (1482) and fault or kill (1520), a timer restart's fault (1664), and the
//! two clears that end the thread: `Command::Stop`'s own (3276) and the one
//! past the loop's closing brace (4161), which covers every other route the
//! loop leaves by breaking — the three breaks in the command select where the
//! channel ends. A frame therefore reads no stale session however the thread
//! ended, a panic unwinding through a drive being the one exception; what
//! such a thread leaves is bounded by the session bounds above, and the frame
//! reads a runtime only for a session that runtime's own thread published, so
//! no live script can read what a dead one left. The three in the held-drive
//! helpers each sit beside the `started.remove` that drops the session, and
//! the two in the start handler retire a mark published before the session
//! was kept (3457's insert comes after them), so there is no path that drops
//! a held session and leaves its mark.
//!
//! A rezzed (`SessionId::Rez`) mark's whole life is the rez run that
//! publishes it: it goes in before the `state_entry` drive (3815) and comes
//! out when that drive returns, whatever it returned (3824), so a rezzed
//! script is never in the map while it is held. `Command::Derez` removes
//! the id from the rezzed set and nothing else (3853-3856), which is why it
//! retires no mark — there is none left to retire, and a region that rezzes
//! and derez's a thousand scripts leaves the map as empty as it started.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::scene::SessionId;

/// The frozen clock's "not frozen" value. [`SharedClock::now_ms`] reads
/// the cell's `u64::MAX` as no freeze; a freeze reading of exactly
/// `u64::MAX` is therefore not expressible, a millisecond count no test
/// or region reaches (the pin's own clock is milliseconds since boot).
const NOT_FROZEN: u64 = u64::MAX;

/// One session's run-time mark: the clock reading its run time started
/// at (`RuntimeState.StartTimeOnSimulator`) and the seconds carried in
/// from earlier sessions (`RuntimeState.OtherRuntime`, which only a
/// state restore sets — a Ferroan restore carries no marks until P4.27c
/// wires host state into the save payload, D181).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RuntimeMark {
    start_ms: u64,
    other_s: f32,
}

impl RuntimeMark {
    /// The pin's `TotalRuntime`: `OtherRuntime + ((now - start) / 1000.0f)`
    /// (`RuntimeState.cs` 296-301), in the pin's own float order — the
    /// millisecond difference converted to `f32`, divided by 1000.0f,
    /// added to `OtherRuntime`. A `now` behind the start wraps the way
    /// C#'s unchecked `UInt64` subtraction wraps, which is what the pin
    /// does with a clock moved backwards.
    fn total_runtime_s(&self, now_ms: u64) -> f32 {
        let delta_ms = now_ms.wrapping_sub(self.start_ms);
        self.other_s + (delta_ms as f32) / 1000.0
    }
}

/// The clock every run-time mark is measured on: the script thread's own
/// monotonic milliseconds since its epoch, or the frozen reading
/// [`ScriptThread::set_region_clock`](crate::ScriptThread::set_region_clock)
/// wrote — the pin's one tick source (`InWorldz.Phlox.Util.Clock`) and
/// its `SetSourceForTesting` seam, shared here so the frame answers a
/// run-time call on the same reading the thread's scheduler uses.
pub struct SharedClock {
    epoch: Instant,
    frozen: AtomicU64,
}

impl SharedClock {
    pub(crate) fn new(epoch: Instant) -> Self {
        Self {
            epoch,
            frozen: AtomicU64::new(NOT_FROZEN),
        }
    }

    /// The epoch the thread's monotonic readings count from. The lane's
    /// own clock shares it (`LaneClock::Monotonic`), as before the split.
    pub fn epoch(&self) -> Instant {
        self.epoch
    }

    /// The reading now: the frozen value when the cell holds one, else
    /// the thread's monotonic milliseconds since the epoch, saturated
    /// the way `region_clock` saturates.
    pub fn now_ms(&self) -> u64 {
        let frozen = self.frozen.load(Ordering::Acquire);
        if frozen == NOT_FROZEN {
            u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
        } else {
            frozen
        }
    }

    /// Freeze the clock at `now`, or lift the freeze with `None`.
    pub(crate) fn freeze(&self, now: Option<u64>) {
        self.frozen
            .store(now.unwrap_or(NOT_FROZEN), Ordering::Release);
    }
}

/// The run-time marks and their clock, shared between the script thread
/// (which publishes a mark where a session is admitted and retires it
/// where the session ends) and the region frame (which answers the three
/// script-time calls from it, D181's answer path).
pub struct SharedRuntime {
    clock: SharedClock,
    marks: Mutex<HashMap<SessionId, RuntimeMark>>,
}

impl SharedRuntime {
    pub(crate) fn new(epoch: Instant) -> Arc<Self> {
        Arc::new(Self {
            clock: SharedClock::new(epoch),
            marks: Mutex::new(HashMap::new()),
        })
    }

    /// The clock the marks are measured on.
    pub fn clock(&self) -> &SharedClock {
        &self.clock
    }

    /// The clock's reading now — the frame answers a run-time call at
    /// this reading, as the pin's `TotalRuntime` reads `Clock.Now` at the
    /// call.
    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    /// Publish a session's mark at `start_ms`: the session started its
    /// run time now, as the pin's fresh `RuntimeState` does
    /// (`RuntimeState.cs` 403). A mark already under the id is replaced —
    /// the admission that made it stale has ended the old session.
    pub fn mark(&self, id: SessionId, start_ms: u64) {
        let mut marks = self.lock_marks();
        marks.insert(
            id,
            RuntimeMark {
                start_ms,
                other_s: 0.0,
            },
        );
    }

    /// Retire a session's mark, where the thread retires the session
    /// itself. An id with no mark is not an error: the retire runs beside
    /// the session's own removal, and a refusal that never admitted the
    /// session has nothing to retire.
    pub fn forget(&self, id: SessionId) {
        let mut marks = self.lock_marks();
        marks.remove(&id);
    }

    /// Drop every mark. The thread runs it twice: on `Command::Stop`, and
    /// past the loop's closing brace, which covers every other route the loop
    /// leaves by breaking — the three breaks in the command select where the
    /// channel ends. A frame therefore reads no stale session however the
    /// thread ended; a panic unwinding through a drive is the one exception,
    /// and what it leaves is bounded by the session bounds the map mirrors.
    pub fn clear(&self) {
        let mut marks = self.lock_marks();
        marks.clear();
    }

    /// The session's run time in seconds at the clock's reading now, or
    /// `None` when no mark is held: the pin's `m_thisScript?.ScriptState`
    /// null answers `0f` only for a script with no state at all, and a
    /// Ferroan session without a mark is the internal mismatch the frame
    /// refuses rather than answer a guess from.
    pub fn runtime_s(&self, id: SessionId) -> Option<f32> {
        let marks = self.lock_marks();
        marks
            .get(&id)
            .map(|mark| mark.total_runtime_s(self.clock.now_ms()))
    }

    /// Reset the session's run time at the reading now: `OtherRuntime` to
    /// 0 and the start to now (`RuntimeState.ResetRuntime`, 565-569).
    /// `false` when no mark is held — the caller's internal mismatch, not
    /// a silent no-op.
    pub fn reset(&self, id: SessionId) -> bool {
        let mut marks = self.lock_marks();
        match marks.get_mut(&id) {
            None => false,
            Some(mark) => {
                mark.start_ms = self.clock.now_ms();
                mark.other_s = 0.0;
                true
            }
        }
    }

    /// `llGetAndResetTime`'s answer at the reading now — the run time
    /// before the reset — and the reset itself, the pin's two calls
    /// (`LSLSystemAPI.cs` 1939-1944) on one reading: under a frozen clock
    /// the pin's own two reads are the same reading, and a live region
    /// gains no more than its clock's own jitter between them.
    pub fn get_and_reset_s(&self, id: SessionId) -> Option<f32> {
        let mut marks = self.lock_marks();
        let mark = marks.get(&id)?;
        let now_ms = self.clock.now_ms();
        let elapsed = mark.total_runtime_s(now_ms);
        if let Some(mark) = marks.get_mut(&id) {
            mark.start_ms = now_ms;
            mark.other_s = 0.0;
        }
        Some(elapsed)
    }

    fn lock_marks(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, RuntimeMark>> {
        self.marks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// A frozen runtime at a base reading, for the arithmetic tests.
    fn frozen_runtime(base: u64) -> Arc<SharedRuntime> {
        let runtime = SharedRuntime::new(Instant::now());
        runtime.clock.freeze(Some(base));
        runtime
    }

    /// The pin's `TotalRuntime` float arithmetic, against the values the
    /// committed recording carries (`fixtures/time-row/measurements.txt`,
    /// `runtime` section — the first round's probe.cs, committed as
    /// `tools/time-oracle`; the pin's own engine answers the same spans
    /// as `fixtures/script-oracle/time.txt`'s `engine-read` lines): each
    /// `now` against the same `start` of 1_000_000, the bits the
    /// recording's `BitConverter.SingleToInt32Bits` printed.
    #[test]
    fn the_runtime_arithmetic_is_the_pins_float_arithmetic() {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        let cases: [(u64, u32); 6] = [
            (1_000_000, 0x0000_0000),  // 0
            (1_002_500, 0x4020_0000),  // 2.5
            (1_000_750, 0x3f40_0000),  // 0.75
            (1_090_061, 0x42b4_1f3b),  // 90.061
            (17_779_717, 0x4683_176f), // 16779.717
            (18_779_717, 0x468a_e76f), // 17779.717
        ];
        for (now, bits) in cases {
            runtime.clock.freeze(Some(now));
            let got = runtime.runtime_s(id).expect("the mark is held");
            assert_eq!(
                got.to_bits(),
                bits,
                "the runtime at {now} is {got:?}, bits {:#x}, not the pin's {bits:#x}",
                got.to_bits()
            );
        }
    }

    /// A mark whose run time was carried in (the pin's restore shape,
    /// `SerializedRuntimeState.cs` 353) adds to the live span: the
    /// recording's `runtime` section measures
    /// `100.25 + 2.5 = 102.75` at bits `42cd8000`.
    #[test]
    fn a_carried_runtime_adds_to_the_live_span() {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        // The pin's restore path sets `OtherRuntime` directly; Ferroan's
        // marks carry 0 until P4.27c, so the test drives the arithmetic
        // through the mark itself.
        {
            let mut marks = runtime.lock_marks();
            marks.get_mut(&id).expect("the mark").other_s = 100.25;
        }
        runtime.clock.freeze(Some(1_002_500));
        let got = runtime.runtime_s(id).expect("the mark is held");
        assert_eq!(got.to_bits(), 0x42cd_8000, "100.25 + 2.5 lost bits");
    }

    /// A clock moved backwards wraps the subtraction the way C#'s
    /// unchecked `UInt64` does — the pin's shape for the same move.
    #[test]
    fn a_backwards_clock_wraps_like_the_pins_unchecked_subtraction() {
        let runtime = frozen_runtime(2_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        runtime.clock.freeze(Some(500_000));
        let got = runtime.runtime_s(id).expect("the mark is held");
        assert!(got.is_finite() && got > 1e15, "the wrap lost: {got}");
        let wrapped = 500_000u64.wrapping_sub(1_000_000);
        assert_eq!(got, 0.0 + (wrapped as f32) / 1000.0);
    }

    /// `get_and_reset_s` answers the span before the reset and leaves the
    /// mark starting at the same reading, exactly 0 after; `reset` alone
    /// leaves it 0 too.
    #[test]
    fn the_reset_answers_the_span_and_leaves_zero() {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        runtime.clock.freeze(Some(1_002_500));
        assert_eq!(runtime.get_and_reset_s(id), Some(2.5));
        assert_eq!(runtime.runtime_s(id), Some(0.0));
        runtime.clock.freeze(Some(1_090_061));
        assert_eq!(runtime.runtime_s(id), Some(87.561f32));
        runtime.reset(id);
        assert_eq!(runtime.runtime_s(id), Some(0.0));
    }

    /// An id with no mark answers `None` on every read, and `forget` and
    /// `clear` retire what was published.
    #[test]
    fn the_marks_follow_the_sessions() {
        let runtime = frozen_runtime(1_000_000);
        let a = SessionId::Item(Uuid::from_u128(510_001));
        let b = SessionId::Rez(7);
        assert_eq!(runtime.runtime_s(a), None);
        runtime.mark(a, 1_000_000);
        runtime.mark(b, 1_000_000);
        runtime.clock.freeze(Some(1_001_000));
        assert_eq!(runtime.runtime_s(a), Some(1.0));
        assert_eq!(runtime.runtime_s(b), Some(1.0));
        runtime.forget(a);
        assert_eq!(runtime.runtime_s(a), None);
        assert_eq!(runtime.runtime_s(b), Some(1.0));
        runtime.clear();
        assert_eq!(runtime.runtime_s(b), None);
    }

    /// The freeze lifts with `None`: the reading falls back to the epoch
    /// basis, small and growing, where the frozen value was large.
    #[test]
    fn the_freeze_lifts() {
        let runtime = SharedRuntime::new(Instant::now());
        runtime.clock.freeze(Some(9_000_000_000));
        assert_eq!(runtime.now_ms(), 9_000_000_000);
        runtime.clock.freeze(None);
        let live = runtime.now_ms();
        assert!(
            live < 60_000,
            "the unfrozen reading is {live} ms, not the thread's own"
        );
    }
}
