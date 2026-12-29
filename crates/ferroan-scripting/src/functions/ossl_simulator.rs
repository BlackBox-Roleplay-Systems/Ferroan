// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q545's three pure bodies — the two memory getters of P4.G22.2 and the
//! console command — behind the pure markers `get_simulator_memory.cpp`,
//! `get_simulator_memory_kb.cpp` and `console_command.cpp` (ids 54502 to
//! 54504, this item's block). The pin's bodies are `LSLSystemAPI.cs`
//! 11846-11852, 11855-11862 and 13133-13139 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, read against
//! `ISystemAPI.cs` 440, 441 and 615 and `Defaults.cs` 4959-4965, 4966-4972
//! and 5760-5766. None of the three reads scene state, so all three are pure
//! bindings and the frame is not crossed:
//!
//! - `osGetSimulatorMemory` answers `Util.GetPhysicalMemUse()` —
//!   `Process.GetCurrentProcess().WorkingSet64` (`Util.cs` 3669-3673) —
//!   clamped to `int.MaxValue` and floored at 0, behind the pin's
//!   `OsslCheck(TlModerate, …)`.
//! - `osGetSimulatorMemoryKB` answers the same reading rounded up to the
//!   next kibibyte before the shift — the pin's
//!   `if ((pws & 0x3FFL) != 0) pws += 0x400L; pws >>= 10;` — clamped to
//!   `int.MaxValue`, behind the same gate line.
//! - `osConsoleCommand(command)` runs `OsslCheck(TlSevere, …)`, then the
//!   pin's `World?.Permissions == null || !CanRunConsoleCommand(m_host
//!   .OwnerID)` refusal and `MainConsole.Instance?.RunCommand(command)`,
//!   answering 1. Ferroan's scene keeps no Permissions module — the pin's
//!   own no-handler rule answers true (`Scene.Permissions.cs` 850-862, and
//!   the harness subscribes none) — and Ferroan holds no console at all
//!   (the recorded position at `crates/ferroan-services/src/account/
//!   commands.rs` 6), so the gate-passing call answers 1 and runs nothing
//!   on either side: the pin's harness runs the command on the no-op test
//!   fake console it installs for every scene (`SceneHelpers.cs` 144,
//!   `MockConsole.cs`), the position the recording holds, under the
//!   stage-2 plan's section 1 rule for a module the region does not
//!   register. The command text crosses the boundary and is not read;
//!   `docs/found/Q545.md` records the whole stance.
//!
//! Each body opens with the pin's own `OsslCheck` line — the full
//! master-switch-then-per-function test ([`crate::executor::ossl_check`],
//! the regex calls' gate line, against the session's held facts and
//! [`NoWorld`](crate::ossl_gate::NoWorld) as every gate row's stance runs) —
//! and a denial maps to [`Outcome::Kill`] as the pure `ossl` bodies map it
//! (Q432d). The generated pure arm runs no gate test of its own; the pin's
//! line decides per body.
//!
//! The working-set reader is the process's own resident set, and only Linux
//! has one: [`physical_mem_use`] reads the bounded `VmRSS` line of
//! `/proc/self/status` — the file the harness's own memory sampler reads
//! (`xtask/src/memory.rs`), bounded here at `STATUS_BYTES` and reported
//! through `script.memory-status-bytes` when the bound fires — and answers
//! `None` on every other host, where the bodies answer the pin's shape with
//! a throw naming the gap. Ferroan's regions run on Linux; the recording is
//! generated and replayed on Linux; the gap is the recorded Ferroan-only
//! state `docs/found/Q545.md` carries, not a silent zero. The arithmetic the
//! pin does over the reading — both clamps and the kibibyte ceil's `& 0x3FF`
//! quirk — is ported exactly and tested as pure functions, so the reading's
//! platform is the only variable the answers carry.
//!
//! The recording is `fixtures/script-oracle/simulator.txt`, written by
//! `tools/script-oracle` from the pin's engine, and
//! `crates/ferroan-scene/src/frame/tests/simulator_replay.rs` replays every
//! section through the region start; the row's values are not compared — the
//! recording holds the types and the verdicts the row's oracle clause names,
//! because a live working set is the harness process's own and moves.

use std::borrow::Cow;

#[cfg(target_os = "linux")]
use ferroan_diag::{Kind, SCRIPT_MEMORY_STATUS_BYTES as STATUS_BYTES_ID, refuse};

use crate::executor::{Outcome, ossl_check};
use crate::ossl_gate::ThreatLevel;

/// The throw text the two memory bodies answer when the host gives no
/// working-set reading: the Ferroan-only state's own name, never the pin's
/// shape (`docs/found/Q545.md`).
const NO_WORKING_SET_READER: &str = "the host working set has no reader on this platform, so the simulator memory calls answer none";

/// One `/proc/self/status` read's byte bound. Linux writes about 1.5 KiB;
/// the kernel's own file is the source, and the bound is Ferroan's guard
/// against a longer one, reported through `script.memory-status-bytes`
/// before a byte of it is kept.
#[cfg(target_os = "linux")]
const STATUS_BYTES: usize = 16 * 1024;

/// The readout's route for the status-read bound.
#[cfg(target_os = "linux")]
const ROUTE: &str = "script.memory";

/// `osGetSimulatorMemory` (LSLSystemAPI.cs 11846-11852): the pin's gate
/// line, then the process working set clamped to `int.MaxValue` and floored
/// at 0.
pub(crate) fn os_get_simulator_memory() -> Outcome {
    if let Err(text) = ossl_check(ThreatLevel::Moderate, "osGetSimulatorMemory") {
        return Outcome::Kill(text.into());
    }
    match physical_mem_use() {
        Some(bytes) => Outcome::Int(memory_bytes_answer(bytes)),
        None => Outcome::Throw(Cow::Borrowed(NO_WORKING_SET_READER)),
    }
}

/// `osGetSimulatorMemoryKB` (LSLSystemAPI.cs 11855-11862): the same gate
/// line and reading, rounded up to the next kibibyte before the shift and
/// clamped to `int.MaxValue`.
pub(crate) fn os_get_simulator_memory_kb() -> Outcome {
    if let Err(text) = ossl_check(ThreatLevel::Moderate, "osGetSimulatorMemoryKB") {
        return Outcome::Kill(text.into());
    }
    match physical_mem_use() {
        Some(bytes) => Outcome::Int(memory_kb_answer(bytes)),
        None => Outcome::Throw(Cow::Borrowed(NO_WORKING_SET_READER)),
    }
}

/// `osConsoleCommand` (LSLSystemAPI.cs 13133-13139): the pin's Severe gate
/// line, then the answer the pin's console branch gives — 1, with nothing
/// run on either side: Ferroan holds no Permissions module to refuse the
/// caller and no console to run a command on, and the pin's harness runs it
/// on its own no-op test fake (`SceneHelpers.cs` 144). The command text is
/// the pin's argument and crosses unbound by the engine's own string cap;
/// the body does not read it, and the module doc carries the stance.
pub(crate) fn os_console_command(_command: &[u8]) -> Outcome {
    if let Err(text) = ossl_check(ThreatLevel::Severe, "osConsoleCommand") {
        return Outcome::Kill(text.into());
    }
    Outcome::Int(1)
}

/// The pin's clamp on the bytes answer: `if (pws > int.MaxValue) return
/// int.MaxValue; return pws < 0 ? 0 : (int)pws;` (11850-11852). The cast is
/// checked by the two branches, so the `as` below only ever sees 0..=i32::MAX.
fn memory_bytes_answer(bytes: i64) -> i32 {
    if bytes > i64::from(i32::MAX) {
        i32::MAX
    } else if bytes < 0 {
        0
    } else {
        bytes as i32
    }
}

/// The pin's kibibyte answer: `if ((pws & 0x3FFL) != 0) pws += 0x400L;
/// pws >>= 10; return pws > int.MaxValue ? int.MaxValue : (int)pws;`
/// (11858-11862). The `& 0x3FF` add-then-shift is the ceil for every
/// non-negative reading; the negative shapes ride the pin's own arithmetic
/// (an `unchecked` `(int)` cast and an arithmetic shift) and are tested
/// against it even though no working set is negative. The add is C#'s
/// unchecked `+` — it wraps where it would overflow, so a debug build never
/// traps where the pin does not; no `WorkingSet64` reading comes near the
/// wrap, and the reachable clamp is the `>` branch's.
fn memory_kb_answer(bytes: i64) -> i32 {
    let mut kib = bytes;
    if (kib & 0x3FF) != 0 {
        kib = kib.wrapping_add(0x400);
    }
    kib >>= 10;
    if kib > i64::from(i32::MAX) {
        i32::MAX
    } else {
        kib as i32
    }
}

/// `Util.GetPhysicalMemUse`'s counterpart: the process's own working set in
/// bytes. Linux reads the kernel's `VmRSS` line for this process — the same
/// figure `WorkingSet64` reports there, in the file
/// `xtask/src/memory.rs`'s sampler reads — and every other host answers
/// `None`, the state the two bodies answer with the throw above.
#[cfg(target_os = "linux")]
pub(crate) fn physical_mem_use() -> Option<i64> {
    use std::io::Read;

    let mut file = std::fs::File::open("/proc/self/status").ok()?;
    let mut text = String::new();
    file.by_ref()
        .take(STATUS_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .ok()?;
    status_reading(&text)
}

/// One status file's bound and parse, split from the read so the test can
/// hand it the shapes the kernel would not. A text past [`STATUS_BYTES`] is
/// not the kernel's file any more: report the bound through the catalog and
/// answer no reading, as a host with no `/proc` does — a half-read figure is
/// worse than none, and the working set the bound guards is the process's
/// own.
#[cfg(target_os = "linux")]
fn status_reading(text: &str) -> Option<i64> {
    if text.len() > STATUS_BYTES {
        refuse(
            STATUS_BYTES_ID,
            Kind::Hard,
            STATUS_BYTES as u64,
            text.len() as u64,
            ROUTE,
        );
        return None;
    }
    vm_rss_bytes(text)
}

/// The `VmRSS:` line of one `/proc/self/status` text in bytes: the figure
/// in kibibytes times 1024, the unit the kernel writes and the file's own
/// `kB` word confirms. A missing or malformed line answers `None`, the
/// throw's shape; a figure too large for `i64` cannot exist in the kernel's
/// own output and answers `None` the same way.
#[cfg(target_os = "linux")]
fn vm_rss_bytes(status: &str) -> Option<i64> {
    for line in status.lines() {
        let Some(rest) = line.strip_prefix("VmRSS:") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let kib: u64 = words.next()?.parse().ok()?;
        if words.next()? != "kB" || words.next().is_some() {
            return None;
        }
        let bytes = kib.checked_mul(1024)?;
        return i64::try_from(bytes).ok();
    }
    None
}

/// No reader on this host: Ferroan's regions run on Linux, and the answer
/// here is the recorded gap (`docs/found/Q545.md`), never a fabricated
/// figure. The whole module the reading needs is gated with the reader, as
/// the Linux-only rule requires.
#[cfg(not(target_os = "linux"))]
pub(crate) fn physical_mem_use() -> Option<i64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::set_ossl_gate_state;
    use crate::ossl_gate::OsslGate;
    use std::sync::Arc;

    /// The gate the command loop would have delivered from one ini text.
    fn gate(ini: &str) -> Arc<OsslGate> {
        Arc::new(
            OsslGate::new(&ferroan_config::Config::parse(ini).expect("the ini parses"))
                .expect("the gate reads"),
        )
    }

    /// The pin's own `OsslCheck` lines: at the gate's own `VeryLow` maximum
    /// the Moderate memory calls and the Severe console call are refused
    /// with the threat text, the function's name and level in it, and the
    /// refusal is the kill the pin's throw becomes.
    #[test]
    fn the_shipped_stance_refuses_the_three_bodies() {
        set_ossl_gate_state(Some(gate("[OSSL]\n")));
        match os_get_simulator_memory() {
            Outcome::Kill(text) => assert!(
                text.contains("osGetSimulatorMemory permission denied.")
                    && text.contains("function threat level is Moderate"),
                "the memory refusal is not the pin's threat text: {text}"
            ),
            _ => panic!("the memory call did not stop"),
        }
        match os_get_simulator_memory_kb() {
            Outcome::Kill(text) => assert!(
                text.contains("osGetSimulatorMemoryKB permission denied.")
                    && text.contains("function threat level is Moderate"),
                "the KB refusal is not the pin's threat text: {text}"
            ),
            _ => panic!("the KB call did not stop"),
        }
        match os_console_command(b"anything") {
            Outcome::Kill(text) => assert!(
                text.contains("osConsoleCommand permission denied.")
                    && text.contains("function threat level is Severe"),
                "the console refusal is not the pin's threat text: {text}"
            ),
            _ => panic!("the console call did not stop"),
        }
        set_ossl_gate_state(None);
    }

    /// The master switch first: with `AllowOSFunctions = false` every body
    /// dies with the bare `Check()`'s text, the upstream "funtions" typo
    /// and all, before the per-function test (OsslGate.cs 121-128).
    #[test]
    fn the_master_switch_refuses_before_the_threat_test() {
        let gate = gate("[OSSL]\nAllowOSFunctions = false\n");
        set_ossl_gate_state(Some(gate));
        for answer in [
            os_get_simulator_memory(),
            os_get_simulator_memory_kb(),
            os_console_command(b"anything"),
        ] {
            match answer {
                Outcome::Kill(text) => assert!(
                    text == "OSSL Permission Error: All unsafe OSSL funtions disabled",
                    "the stop is not the master switch's text: {text}"
                ),
                _ => panic!("the call did not stop with the master switch's text"),
            }
        }
        set_ossl_gate_state(None);
    }

    /// The per-function `Allow_` line beats the threat level, both ways:
    /// `true` lets the call reach its body at the shipped maximum, and
    /// `false` refuses with the pin's `disabled in region configuration`
    /// text (OsslGate.cs 213-215) — the shape the recording's `allow-line`
    /// and `console-disabled` sections hold.
    #[test]
    fn the_allow_line_is_read_per_function() {
        set_ossl_gate_state(Some(gate(
            "[OSSL]\nAllow_osGetSimulatorMemory = true\nAllow_osConsoleCommand = false\n",
        )));
        match os_get_simulator_memory() {
            Outcome::Kill(text) => panic!("the true line refused the call: {text}"),
            // The reading's own answer: Linux's live working set, the
            // recorded gap's throw on every other host. Neither is a kill,
            // and both are the body past its gate line.
            Outcome::Int(bytes) => assert!(bytes >= 0, "the answer is negative: {bytes}"),
            Outcome::Throw(text) => assert!(
                text == NO_WORKING_SET_READER,
                "the throw is not the gap's own text: {text}"
            ),
            // Both shout variants are named rather than left to a catch-all:
            // the gate's answer is a kill, so either of them means the body
            // ran past its gate line, and the two differ in nothing the
            // message here carries.
            Outcome::Shout(text) | Outcome::ShoutPlain(text) => {
                panic!("the allowed call shouted: {text}")
            }
            Outcome::Str(_) => panic!("the allowed call answered text"),
        }
        match os_console_command(b"anything") {
            Outcome::Kill(text) => assert!(
                text == "OSSL Permission Error: osConsoleCommand disabled in region configuration",
                "the false line's stop is not the pin's text: {text}"
            ),
            Outcome::Int(one) => panic!("the false line let the call answer {one}"),
            Outcome::Throw(text) => panic!("the false line let the call throw: {text}"),
            Outcome::Shout(text) | Outcome::ShoutPlain(text) => {
                panic!("the false line let the call shout: {text}")
            }
            Outcome::Str(_) => panic!("the false line let the call answer text"),
        }
        set_ossl_gate_state(None);
    }

    /// The console body's answer: past its Severe gate line the pin's
    /// console branch answers 1 — the harness's console is the no-op test
    /// fake and Ferroan's is none at all — and the command text is not
    /// read: the empty and the long commands answer alike.
    #[test]
    fn the_console_body_answers_one_for_every_command() {
        set_ossl_gate_state(Some(gate("[OSSL]\nAllow_osConsoleCommand = true\n")));
        for command in [
            b"".as_slice(),
            b"q545-noop",
            b"a very long command".as_slice(),
        ] {
            match os_console_command(command) {
                Outcome::Int(one) => assert_eq!(one, 1, "the console answer is not 1"),
                Outcome::Kill(text) => panic!("the allowed console call died: {text}"),
                Outcome::Throw(text) => panic!("the allowed console call threw: {text}"),
                Outcome::Shout(text) | Outcome::ShoutPlain(text) => {
                    panic!("the allowed console call shouted: {text}")
                }
                Outcome::Str(_) => panic!("the allowed console call answered text"),
            }
        }
        set_ossl_gate_state(None);
    }

    /// The bytes clamp, against the pin's `if (pws > int.MaxValue) return
    /// int.MaxValue; return pws < 0 ? 0 : (int)pws;`: the ceiling, the
    /// floor, the exact boundary and a live working set's own magnitude.
    #[test]
    fn the_bytes_clamp_matches_the_pin() {
        assert_eq!(memory_bytes_answer(i64::MAX), i32::MAX);
        assert_eq!(memory_bytes_answer(i64::from(i32::MAX) + 1), i32::MAX);
        assert_eq!(memory_bytes_answer(i64::from(i32::MAX)), i32::MAX);
        assert_eq!(memory_bytes_answer(-1), 0);
        assert_eq!(memory_bytes_answer(i64::MIN), 0);
        assert_eq!(memory_bytes_answer(0), 0);
        assert_eq!(memory_bytes_answer(371_159_120), 371_159_120);
    }

    /// The kibibyte ceil, against the pin's
    /// `if ((pws & 0x3FFL) != 0) pws += 0x400L; pws >>= 10;`: the exact
    /// kibibytes stay, every remainder rides up, the boundary pair is the
    /// ceil's, and the two negative shapes ride the pin's own arithmetic —
    /// -1 rounds to 0 through the add-then-shift and -1024 answers -1
    /// through the unchecked cast — which no working set reaches and which
    /// are held so the port is exact where the pin is exact.
    #[test]
    fn the_kb_ceil_matches_the_pin() {
        assert_eq!(memory_kb_answer(0), 0);
        assert_eq!(memory_kb_answer(1), 1);
        assert_eq!(memory_kb_answer(1023), 1);
        assert_eq!(memory_kb_answer(1024), 1);
        assert_eq!(memory_kb_answer(1025), 2);
        assert_eq!(memory_kb_answer(1536), 2);
        assert_eq!(memory_kb_answer(2047), 2);
        assert_eq!(memory_kb_answer(2048), 2);
        assert_eq!(memory_kb_answer(2049), 3);
        // The reachable clamp: the exact `int.MaxValue` kibibytes of reading,
        // and one kibibyte past it.
        assert_eq!(memory_kb_answer(i64::from(i32::MAX) * 1024), i32::MAX);
        assert_eq!(memory_kb_answer((i64::from(i32::MAX) + 1) * 1024), i32::MAX);
        assert_eq!(memory_kb_answer(-1), 0);
        assert_eq!(memory_kb_answer(-1024), -1);
        assert_eq!(memory_kb_answer(371_159_120), 362_461);
    }

    /// The `VmRSS` line's parse: the kernel's own shape with its aligned
    /// column, a missing line, a malformed one and a figure past `i64` —
    /// the four the reader can meet, the last two answering the throw's
    /// `None` and never a half-read figure.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_vm_rss_parse_reads_the_kernel_line() {
        let text = "Name:\tjava\nVmRSS:\t     12345 kB\nThreads:\t2\n";
        assert_eq!(vm_rss_bytes(text), Some(12_641_280));
        assert_eq!(vm_rss_bytes("Name:\tjava\nVmHWM: 99999 kB\n"), None);
        assert_eq!(vm_rss_bytes("VmRSS: 12345\n"), None);
        assert_eq!(vm_rss_bytes("VmRSS: 12345 kB extra\n"), None);
        assert_eq!(vm_rss_bytes("VmRSS: x kB\n"), None);
        assert_eq!(vm_rss_bytes("VmRSS: 999999999999999999999999 kB\n"), None);
    }

    /// The bound's own witness: a status text past [`STATUS_BYTES`] is
    /// refused whole and answers no reading, even when the line the reader
    /// wants is inside the bound — the figure a longer file would report is
    /// the figure the guard exists to drop, so the test holds the text with
    /// a valid `VmRSS` line and junk past the bound and reads `None` where
    /// the parse alone would answer `Some`. Remove the bound and this goes
    /// red.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_status_read_is_bounded_whole() {
        let valid = "Name:\tferroan\nVmRSS:\t     12345 kB\n";
        assert_eq!(status_reading(valid), Some(12_641_280));
        let mut over = String::from(valid);
        over.push_str(&"x".repeat(STATUS_BYTES + 1 - over.len()));
        assert_eq!(over.len(), STATUS_BYTES + 1);
        assert_eq!(status_reading(&over), None);
    }
}
