// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `ll` teleport throttle (Q482d, row P4.G9.8d): the per-script token
//! bucket the pin stands in front of its three `ll` teleport functions, with
//! its burst, its refill and its lockout.
//!
//! Ported from OpenSim-NGC/OpenSim-Tranquillity
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the three constants
//! (`SlTeleportBurst`, `SlTeleportRefillMs`, `SlTeleportLockoutMs`), the
//! bucket's fields and `SlTeleportThrottleAllows`, and the shout text of the
//! three call sites. `docs/found/Q482d.md` records what differs and why, and
//! `notice/q482d-teleport-throttle.md` the sources.
//!
//! The bucket belongs to the script and not to the prim. The pin's own comment
//! at the constants says the wiki names no scope and that `LSLSystemAPI` is
//! per script, and one instance is built per item when the script finishes
//! loading (`PhloxExecutionScheduler.cs` `FinishedLoading`). A script reset
//! does not clear it: `ResetNow` reuses the same interpreter and syscall shim,
//! and `OnScriptReset` touches the listens, the grants, the permissions and
//! the *reset* throttle only, never these fields. Only a fresh load or an
//! unload builds a new bucket, so hold one [`TeleportThrottle`] per script
//! for as long as the interpreter lives.
//!
//! Three things differ from the pin, each recorded in `docs/found/Q482d.md`:
//!
//! - **The clock is a parameter.** The pin reads `Environment.TickCount64`
//!   inside the lock: the wall clock the engine's frozen-clock seam
//!   (`InWorldz.Phlox.Util.Clock.SetSourceForTesting`) does not stop, unlike
//!   the reset throttle in the same file, which reads `Clock.Now`. The
//!   harness cannot move it and a replay cannot inject it, so
//!   [`TeleportThrottle::allows`] takes the reading and the caller supplies
//!   it. The bucket only ever reads a difference between two readings, so the
//!   base is free, and the region that binds these functions passes its own
//!   monotonic clock.
//! - **The refusal reports.** The pin's refusal is silent. AGENTS.md §6 wants
//!   every bound to leave a readout, so a refusal counts and logs under
//!   `script.teleport-throttle-lockout`, with the lockout the pin arms as the
//!   configured value and the milliseconds of it still running when this call
//!   was refused as the observed one.
//! - **The shout is built here and not spoken.** Each of the pin's three call
//!   sites shouts its own text on the debug channel through `ShoutError`,
//!   which prefixes `Script error: ` and caps the text at 1,024 UTF-8 bytes.
//!   The three functions are not bound on this branch — Q482b owns them and
//!   is gated on this row — so [`TeleportCall::shout`] hands the row that
//!   binds them the exact text, and the cap is not carried here because all
//!   three texts are fixed literals far under it.

use ferroan_diag::{Kind, SCRIPT_TELEPORT_THROTTLE_LOCKOUT, refuse};

/// The pin's `SlTeleportBurst`: the tokens a fresh bucket holds, and the most
/// the refill ever brings it back to.
pub const SL_TELEPORT_BURST: f64 = 4.0;

/// The pin's `SlTeleportRefillMs`: milliseconds one refilled token costs.
pub const SL_TELEPORT_REFILL_MS: u64 = 1400;

/// The pin's `SlTeleportLockoutMs`: milliseconds an empty bucket locks the
/// script out of every one of the three functions.
pub const SL_TELEPORT_LOCKOUT_MS: u64 = 10000;

/// The three `ll` functions the pin's throttle stands in front of, and no
/// other: `llTeleportAgent` on its empty-landmark leg, `llTeleportAgent` on
/// its landmark leg, and `llTeleportAgentGlobalCoords`. An exhaustive read of
/// the pin finds no fourth call site, and `llTeleportAgentHome`, the three
/// `osTeleportAgent` forms and the three `osTeleportOwner` forms never reach
/// the bucket. The enum is what makes "and nowhere else" structural: a fourth
/// variant is a call site the pin does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeleportCall {
    /// `llTeleportAgent` with an empty landmark argument, which sends the
    /// avatar to a position in the current region.
    Agent,
    /// `llTeleportAgent` with a landmark the object's inventory holds. The
    /// pin reaches the throttle only after it has found the landmark, so a
    /// missing one returns before the bucket and spends no token.
    AgentLandmark,
    /// `llTeleportAgentGlobalCoords`, which sends the avatar to global
    /// coordinates. The pin reaches the throttle first, before the handle
    /// arithmetic.
    AgentGlobalCoords,
}

impl TeleportCall {
    /// The LSL name the pin's own shout carries, and the route the refusal
    /// readout names.
    pub fn fn_name(self) -> &'static str {
        match self {
            Self::Agent | Self::AgentLandmark => "llTeleportAgent",
            Self::AgentGlobalCoords => "llTeleportAgentGlobalCoords",
        }
    }

    /// The shout the pin's call site makes when the bucket refuses this call,
    /// without the `Script error: ` prefix `ShoutError` adds and without its
    /// 1,024-byte cap, which a fixed literal of this length is far under. The
    /// channel is the debug channel the pin's `ShoutError` speaks on,
    /// [`crate::thread::DEBUG_CHANNEL`].
    pub fn shout(self) -> &'static str {
        match self {
            Self::Agent | Self::AgentLandmark => {
                "llTeleportAgent: Too many teleports; throttled for 10 seconds."
            }
            Self::AgentGlobalCoords => {
                "llTeleportAgentGlobalCoords: Too many teleports; throttled for 10 seconds."
            }
        }
    }
}

/// One script's teleport bucket: the pin's four fields and its one method.
///
/// Not `Send` or `Sync` of its own account beyond what the fields carry; the
/// pin guards it with a lock because Phlox runs one script's events on
/// several threads, and Ferroan runs one script's session on the script
/// thread (D6), so one thread holds the bucket and no lock is needed here.
#[derive(Debug, Clone)]
pub struct TeleportThrottle {
    /// The tokens left, fractional. The pin's refill adds a fraction and the
    /// bucket keeps it, so four calls a second apart refill exactly one token
    /// and none is lost to a truncated count.
    tokens: f64,
    /// The reading the last refill charged from.
    last_ms: u64,
    /// The reading the lockout runs until; zero while the bucket is not
    /// locked.
    locked_until_ms: u64,
}

impl TeleportThrottle {
    /// A fresh bucket, full and timed from `now_ms`, as the pin's fields are
    /// initialised when the script finishes loading.
    pub fn new(now_ms: u64) -> Self {
        Self {
            tokens: SL_TELEPORT_BURST,
            last_ms: now_ms,
            locked_until_ms: 0,
        }
    }

    /// One call's trip through the bucket: the pin's `SlTeleportThrottleAllows`
    /// with `now` read from the caller instead of from the wall clock.
    ///
    /// `true` spends a token and lets the teleport through. `false` refuses
    /// it, in one of two ways the bucket tells apart only by time. The
    /// lockout is still running, and **nothing moved**: the pin returns at the
    /// top of the lock, so the refusal neither extends the lockout nor
    /// advances the refill reading, and the calls that follow it are refused
    /// for exactly as long as the first one was. Or the bucket was empty, the
    /// fractional refill still applied and the refill reading still advanced,
    /// and the lockout is armed for [`SL_TELEPORT_LOCKOUT_MS`] from `now_ms`.
    ///
    /// A call the pin never brings to the bucket spends nothing here, because
    /// the pin returns before it: one [`SlTeleportTarget`] turned the avatar
    /// away, or a landmark the inventory does not hold.
    ///
    /// [`SlTeleportTarget`]: `LSLSystemAPI.SlTeleportTarget` at the pin.
    pub fn allows(&mut self, now_ms: u64, call: TeleportCall) -> bool {
        if now_ms < self.locked_until_ms {
            self.refuse(call, now_ms);
            return false;
        }
        // The pin subtracts two `Environment.TickCount64` readings, which
        // cannot go backwards. An injected reading can, and a reading that did
        // would take tokens away from the script, so it charges nothing
        // instead.
        let elapsed = now_ms.saturating_sub(self.last_ms);
        let refill = elapsed as f64 / SL_TELEPORT_REFILL_MS as f64;
        self.tokens = SL_TELEPORT_BURST.min(self.tokens + refill);
        self.last_ms = now_ms;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            return true;
        }
        self.locked_until_ms = now_ms + SL_TELEPORT_LOCKOUT_MS;
        self.refuse(call, now_ms);
        false
    }

    /// The readout AGENTS.md §6 asks for: the lockout the pin arms, and the
    /// milliseconds of it still running when this call was refused. Both
    /// refusals report, the one that arms the lockout at its whole length and
    /// the ones inside it counting down.
    fn refuse(&self, call: TeleportCall, now_ms: u64) {
        let remaining = self.locked_until_ms.saturating_sub(now_ms);
        refuse(
            SCRIPT_TELEPORT_THROTTLE_LOCKOUT,
            Kind::Hard,
            SL_TELEPORT_LOCKOUT_MS,
            remaining,
            call.fn_name(),
        );
    }
}

// The tests below are the bucket's arithmetic and nothing else. The readout
// the refusals leave — the counter, and the configured and observed figures on
// its log line — is asserted in `tests/teleport_throttle_run.rs`, which is a
// binary of its own: the counter is process-global and most of these tests
// refuse on the same id, so a delta taken here would read another test's
// refusals as its own.

#[cfg(test)]
mod tests {
    use super::*;

    /// Four calls at one reading spend the burst, as the pin's fourth call
    /// does: the refill of a zero elapsed time adds nothing.
    fn spend_the_burst(bucket: &mut TeleportThrottle, at: u64) {
        for _ in 0..4 {
            assert!(bucket.allows(at, TeleportCall::Agent));
        }
    }

    #[test]
    fn the_three_figures_are_the_pins_own() {
        assert_eq!(SL_TELEPORT_BURST, 4.0);
        assert_eq!(SL_TELEPORT_REFILL_MS, 1400);
        assert_eq!(SL_TELEPORT_LOCKOUT_MS, 10000);
    }

    #[test]
    fn a_fresh_bucket_answers_four_calls_and_refuses_the_fifth() {
        let mut bucket = TeleportThrottle::new(1_000);
        let got: Vec<bool> = (0..5)
            .map(|_| bucket.allows(1_000, TeleportCall::Agent))
            .collect();
        assert_eq!(got, vec![true, true, true, true, false]);
    }

    #[test]
    fn a_call_inside_the_lockout_moves_nothing_and_does_not_extend_it() {
        let mut bucket = TeleportThrottle::new(0);
        spend_the_burst(&mut bucket, 0);
        // The fifth call finds the bucket empty and arms the lockout to 10_001.
        assert!(!bucket.allows(1, TeleportCall::Agent));
        // A call at 9_999 is inside the lockout. The pin returns at the top of
        // the lock, so this neither spends a token nor pushes the expiry out:
        // if it did, the call at 10_050 would still be refused.
        assert!(!bucket.allows(9_999, TeleportCall::Agent));
        assert!(bucket.allows(10_050, TeleportCall::Agent));
    }

    #[test]
    fn the_lockout_expires_and_the_bucket_comes_back_full() {
        let mut bucket = TeleportThrottle::new(0);
        spend_the_burst(&mut bucket, 0);
        assert!(!bucket.allows(0, TeleportCall::Agent));
        // Ten seconds and one millisecond later the lockout has run out, and
        // the refill reading it left behind is ten seconds old, so the bucket
        // is at its burst again: four answered, the fifth refused.
        for i in 0..4 {
            assert!(
                bucket.allows(10_001 + i, TeleportCall::Agent),
                "call {i} past the lockout must be answered"
            );
        }
        assert!(!bucket.allows(10_005, TeleportCall::Agent));
    }

    #[test]
    fn the_refill_costs_one_token_per_period() {
        // A bucket emptied at 0 and then waited out: one token comes back every
        // 1400 ms, and a call one millisecond short of the period is refused.
        for (waited, answered) in [
            (1_399, false),
            (1_400, true),
            (2_799, true),
            (2_800, true),
            (6_999, true),
            (7_000, true),
        ] {
            let mut bucket = TeleportThrottle::new(0);
            spend_the_burst(&mut bucket, 0);
            assert_eq!(
                bucket.allows(waited, TeleportCall::Agent),
                answered,
                "a call {waited} ms after the burst"
            );
        }
    }

    #[test]
    fn the_refill_never_brings_the_bucket_above_the_burst() {
        let mut bucket = TeleportThrottle::new(0);
        // A minute of waiting refills to the burst and no further, so the
        // minute buys four calls and not forty-three.
        for i in 0..4 {
            assert!(bucket.allows(60_000, TeleportCall::Agent), "call {i}");
        }
        assert!(!bucket.allows(60_000, TeleportCall::Agent));
    }

    #[test]
    fn the_three_functions_share_one_bucket() {
        let mut bucket = TeleportThrottle::new(0);
        assert!(bucket.allows(0, TeleportCall::Agent));
        assert!(bucket.allows(0, TeleportCall::AgentLandmark));
        assert!(bucket.allows(0, TeleportCall::AgentGlobalCoords));
        assert!(bucket.allows(0, TeleportCall::Agent));
        // The fifth call is refused from whichever function makes it: the
        // bucket belongs to the script and not to the function or the prim.
        assert!(!bucket.allows(0, TeleportCall::AgentGlobalCoords));
    }

    #[test]
    fn a_reading_that_goes_backwards_charges_nothing() {
        let mut bucket = TeleportThrottle::new(1_000);
        assert!(bucket.allows(1_000, TeleportCall::Agent));
        // The pin's clock cannot go backwards, so it never has to answer this;
        // an injected one can, and a negative refill would take a token the
        // script has already been told it has.
        for _ in 0..3 {
            assert!(bucket.allows(500, TeleportCall::Agent));
        }
        assert!(!bucket.allows(500, TeleportCall::Agent));
    }

    #[test]
    fn each_call_carries_the_pins_own_shout_and_name() {
        assert_eq!(
            TeleportCall::Agent.shout(),
            "llTeleportAgent: Too many teleports; throttled for 10 seconds."
        );
        assert_eq!(
            TeleportCall::AgentLandmark.shout(),
            TeleportCall::Agent.shout()
        );
        assert_eq!(
            TeleportCall::AgentGlobalCoords.shout(),
            "llTeleportAgentGlobalCoords: Too many teleports; throttled for 10 seconds."
        );
        assert_eq!(TeleportCall::Agent.fn_name(), "llTeleportAgent");
        assert_eq!(TeleportCall::AgentLandmark.fn_name(), "llTeleportAgent");
        assert_eq!(
            TeleportCall::AgentGlobalCoords.fn_name(),
            "llTeleportAgentGlobalCoords"
        );
    }
}
