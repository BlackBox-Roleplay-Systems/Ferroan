// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! P4.F2.4b (Q358), the key branch of `ll.ListStatistics` at the script
//! memory limit. The 9 December 2026 review found the collection loop's key
//! cast allocating on the Lua heap — a closure and its debug name, and a
//! string for a compressed key's text — over the live `std::vector` of
//! collected numbers. The shim builds with `LUA_USE_LONGJMP`, so an
//! allocation under the 131072-byte limit raised "not enough memory" past
//! the vector's destructor: every refused call stranded its buffer and made
//! the jump undefined behaviour, and a script could grow the region
//! process's native heap without bound by looping a `pcall`. The collected
//! numbers now live in a Lua-owned buffer whenever the list holds a key
//! (the review's own option), which the engine's GC frees when a raise
//! unwinds the call.
//!
//! This test runs the review's own shape: a 1024-element list of generated
//! keys, the memory filled with held 64-byte buffers until
//! `buffer.create` refuses, then 4000 `pcall(ll.ListStatistics, 6, keys)`
//! rounds. Every round must refuse cleanly — the verdict counts them — and
//! the process's resident set must not grow past the limit below. The
//! pre-fix code refuses the same 4000 rounds and strands 4000 × 8 KB
//! reserves — the review measured 17.4 MB of RSS growth over them, and the
//! pre-fix mutation re-measured 34,348 kB here; the threshold sits under
//! both the fixed code's real growth (the fill and the list, a few hundred
//! kB) and the leaked shape's. A numeric
//! control list answers 3 at the same cap — the collection pass allocates
//! nothing on the Lua heap without a key, so the refusal is the key branch's
//! memory and not a dead function — which also rejects an implementation
//! that refused every call, and one that never filled the memory, since the
//! free-byte readout and the refusal count are checked before the verdict.
//!
//! The second test runs the same shape against `ll.ListRandomize`, whose
//! pre-fix rebuild loop held a `std::vector` of the permutation across
//! `lua_createtable` — the same raise-over-a-destructor shape the review
//! found in the statistics collection, in this row's own randomize path. The
//! permutation now lives in a Lua-owned buffer allocated before anything
//! else that could raise exists; a 1024-element list with a stride of 1
//! needs 4 KB per call, so the pre-fix shape would strand about 16 MB over
//! 4000 refused rounds against the same 4 MB bound. A control randomize
//! before the fill must answer a 1024-element table — the refusals are the
//! cap's memory and not a dead function.
//!
//! Each test's measurement window is serialized by the lock below: the
//! resident set is process-wide and cargo runs a file's tests in parallel
//! threads, so without it one test's fill and rounds land inside the other's
//! window — under the randomize mutation both tests reddened on the shared
//! growth even though only the randomize path leaked. The lock takes the
//! poisoned state too, so a failing sibling cannot cascade a false red.
//!
//! The whole file is Linux-only: the native-heap measurement reads
//! `/proc/self/status`, and on the other runners the helper would be unused
//! with warnings denied, the shape `tests/archive_space.rs` documents. The
//! behaviour itself is not Linux-only — `tests/stats_oracle.rs` carries the
//! key element's value on every runner.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;
use std::sync::Mutex;

/// Serializes the two measurement windows: VmRSS is process-wide and cargo
/// runs a file's tests in parallel threads, so one test's fill and rounds
/// would otherwise land inside the other's before/after window and be
/// attributed to it. The scripts themselves are independent; only the
/// measurement is ordered. A test that fails while holding the lock poisons
/// it, and the lock takes the poisoned state — the sibling's own verdict and
/// growth must still be the sibling's.
static MEASUREMENT: Mutex<()> = Mutex::new(());

/// The resident set of this process, in kB, from /proc/self/status.
fn resident_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let text = rest.trim();
            let kb = text.strip_suffix(" kB").unwrap_or(text);
            return kb.parse().unwrap();
        }
    }
    panic!("no VmRSS line in /proc/self/status");
}

/// 4 MB: above the fixed code's real growth (the fill and the list, a few
/// hundred kB), below a quarter of the 17.4 MB the review measured and an
/// eighth of the 34,348 kB the pre-fix mutation measured over the same 4000
/// rounds of a 1024-element list.
const GROWTH_LIMIT_KB: u64 = 4 * 1024;

#[test]
fn the_refused_key_calls_do_not_grow_the_native_heap() {
    const SLUA: &[u8] = b"local msgs = {\"memcap-ok\", \"memcap-refused\", \"memcap-free\", \"memcap-nums\", \"memcap-build\"}\n\
        local built = true\n\
        local keys = {}\n\
        for i = 1, 1024 do\n\
            local ok, k = pcall(ll.GenerateKey)\n\
            if not ok then\n\
                built = false\n\
                break\n\
            end\n\
            keys[i] = k\n\
        end\n\
        local nums = {1, 2}\n\
        local junk = {}\n\
        while true do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n\
                break\n\
            end\n\
            junk[#junk + 1] = b\n\
        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(ll.ListStatistics, 6, keys)\n\
            if not ok then\n\
                refused = refused + 1\n\
            end\n\
        end\n\
        local free = ll.GetFreeMemory()\n\
        local control = ll.ListStatistics(6, nums)\n\
        if not built then\n\
            ll.Say(0, msgs[5])\n\
        elseif free > 1023 then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        elseif control ~= 3 then\n\
            ll.Say(0, msgs[4])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    let _guard = MEASUREMENT.lock().unwrap_or_else(|e| e.into_inner());
    let mut worker = ScriptThread::start().unwrap();
    let before = resident_kb();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the memory-cap script ran");
    let after = resident_kb();
    worker.stop().unwrap();
    assert_eq!(
        said.channel, 0,
        "the memory-cap script did not say on channel 0"
    );
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "memcap-ok", "the memory-cap run's verdict differs");
    let growth = after.saturating_sub(before);
    assert!(
        growth < GROWTH_LIMIT_KB,
        "4000 refused key calls grew the native heap by {growth} kB; the key branch must not strand the collected numbers"
    );
}

#[test]
fn the_refused_randomize_calls_do_not_grow_the_native_heap() {
    const SLUA: &[u8] =
        b"local msgs = {\"rand-ok\", \"rand-refused\", \"rand-free\", \"rand-ctrl\"}\n\
        local list = {}\n\
        for i = 1, 1024 do\n\
            list[i] = i\n\
        end\n\
        local okc, control = pcall(ll.ListRandomize, list, 1)\n\
        local ctrl_ok = okc and type(control) == \"table\" and #control == 1024\n\
        control = nil\n\
        local junk = {}\n\
        while true do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n\
                break\n\
            end\n\
            junk[#junk + 1] = b\n\
        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(ll.ListRandomize, list, 1)\n\
            if not ok then\n\
                refused = refused + 1\n\
            end\n\
        end\n\
        local free = ll.GetFreeMemory()\n\
        if not ctrl_ok then\n\
            ll.Say(0, msgs[4])\n\
        elseif free > 1023 then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    let _guard = MEASUREMENT.lock().unwrap_or_else(|e| e.into_inner());
    let mut worker = ScriptThread::start().unwrap();
    let before = resident_kb();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the memory-cap script ran");
    let after = resident_kb();
    worker.stop().unwrap();
    assert_eq!(
        said.channel, 0,
        "the memory-cap script did not say on channel 0"
    );
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "rand-ok", "the memory-cap run's verdict differs");
    let growth = after.saturating_sub(before);
    assert!(
        growth < GROWTH_LIMIT_KB,
        "4000 refused randomize calls grew the native heap by {growth} kB; the permutation must not strand the order vector"
    );
}
