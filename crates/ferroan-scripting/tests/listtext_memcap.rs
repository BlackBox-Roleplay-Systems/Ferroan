// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.F2.5 (Q359), the five list-text functions at the script memory limit.
//! The self-review of the rebase round flagged the bug class Q358 recorded
//! for the statistics and randomize paths: the two joins accumulated the
//! joined text in a native `std::string` while the element casts were live,
//! and the parse buffered the separator and spacer texts and the tokens in
//! native `std::vector`s while the collection casts, the table creation and
//! the token pushes were live. The engine builds with `LUA_USE_LONGJMP`
//! (the note in `stats_memcap.rs`): the 131072-byte limit refuses a Lua-heap
//! allocation by longjmp, which skips the destructors of the C++ frames it
//! jumps over, so every refused call stranded its native buffers and a
//! script could grow the region process's native heap without bound by
//! looping a `pcall` — and the native copies were memory the limit never
//! charged at all. The fix follows the Q358 pattern: the joins measure in
//! Lua strings, fill a `lua_newbuffer` and return one charged push of the
//! buffer's bytes; the parse holds the separator and spacer texts on the
//! stack as Lua strings and pushes each token into a table created before
//! the walk, so the whole result is charged against the script's own limit.
//!
//! These tests replay the review's cap-refusal shape over all five
//! functions: fill the memory with held 64-byte buffers, run 4000 `pcall`
//! rounds, count the refusals, and measure the resident set around the
//! window. A small control call before the fill rejects an implementation
//! that refuses everything and one that was never filled. The two joins use
//! a list of sixteen 4096-character strings and stop the fill with a 4096
//! -byte window: the casts of string elements allocate nothing beyond the
//! closure and its name, so the pre-fix shape built its whole 64 kB native
//! text inside the window and was refused by the final push — the pre-fix
//! mutation measures 272,500 kB over the 4000 rounds for `llList2CSV` and
//! 272,448 kB for `llDumpList2String`. The parse functions take an
//! 8192-byte source and explicit nil separator and spacer lists — the
//! pin's "no list at all" shape, and a shape that allocates nothing before
//! the call, so the walk runs in pure C++ and the first Lua allocation
//! inside it is the refusal in either version; the pre-fix mutation
//! measures 32,948 kB and 32,952 kB, one 8 kB `std::string` token stranded
//! per refused call. `llCSV2List` holds no native object in any version;
//! its loop stays green under the mutation as a guard. The post-fix code
//! strands nothing in any of the five, and the growth bound sits above the
//! fills' own few hundred kB and below an eighth of the smallest leak
//! measured here.
//!
//! The resident set is process-wide and cargo runs a file's tests in
//! parallel threads, so every measurement window takes the shared lock —
//! the shape `stats_memcap.rs` documents, poison state included.
//!
//! The whole file is Linux-only: the native-heap measurement reads
//! `/proc/self/status`, the shape `tests/archive_space.rs` documents. The
//! behaviour itself is not Linux-only — `tests/listtext_oracle.rs` carries
//! the values on every runner.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;
use std::sync::Mutex;

/// Serializes the measurement windows: VmRSS is process-wide, so one test's
/// fill and rounds would otherwise land inside another's before/after
/// window. A test that fails while holding the lock poisons it, and the
/// lock takes the poisoned state — the sibling's verdict and growth must
/// still be the sibling's.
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

/// 4 MB: above the fixed code's real growth (the fills and the inputs, a
/// few hundred kB) and below an eighth of the smallest pre-fix leak
/// measured here — 32,948 kB over the 4000 rounds for the parses, whose
/// 8192-byte token the pre-fix walk strands on every refused call; the
/// joins' final-push refusal strands about 68 kB per round.
const GROWTH_LIMIT_KB: u64 = 4 * 1024;

/// Runs one cap-refusal window: the script says its verdict, the run must
/// say on channel 0, the verdict must be the ok message and the resident
/// set must not grow past the bound. Every test's Lua source ends with the
/// verdict `ll.Say`s; the assertions are on the final string.
fn assert_window(slua: &[u8], verdict: &str, what: &str) {
    let _guard = MEASUREMENT.lock().unwrap_or_else(|e| e.into_inner());
    let mut worker = ScriptThread::start().unwrap();
    let before = resident_kb();
    let (said, _) = worker
        .run_script(slua, false)
        .expect("the memory-cap script ran");
    let after = resident_kb();
    worker.stop().unwrap();
    assert_eq!(
        said.channel, 0,
        "the memory-cap script did not say on channel 0"
    );
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, verdict, "the {what} run's verdict differs");
    let growth = after.saturating_sub(before);
    assert!(
        growth < GROWTH_LIMIT_KB,
        "4000 refused {what} calls grew the native heap by {growth} kB; \
         the list-text functions must not strand a native buffer"
    );
}

#[test]
fn the_refused_list2csv_calls_do_not_grow_the_native_heap() {
    const SLUA: &[u8] = b"local msgs = {\"l2csv-ok\", \"l2csv-refused\", \"l2csv-ctrl\"}\n\
        local ctrl = ll.List2CSV({\"a\", \"b\"})\n\
        local list = {}\n\
        local chunk = string.rep(\"x\", 4096)\n\
        for i = 1, 16 do\n            list[i] = i .. chunk\n        end\n\
        local junk = {}\n\
        while ll.GetFreeMemory() > 4096 do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n                break\n            end\n\
            junk[#junk + 1] = b\n        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(ll.List2CSV, list)\n\
            if not ok then\n                refused = refused + 1\n            end\n\
        end\n\
        if ctrl ~= \"a, b\" then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    assert_window(SLUA, "l2csv-ok", "llList2CSV");
}

#[test]
fn the_refused_dump_list2string_calls_do_not_grow_the_native_heap() {
    const SLUA: &[u8] = b"local msgs = {\"dump-ok\", \"dump-refused\", \"dump-ctrl\"}\n\
        local ctrl = ll.DumpList2String({\"a\", \"b\"}, \"|\")\n\
        local list = {}\n\
        local chunk = string.rep(\"x\", 4096)\n\
        for i = 1, 16 do\n            list[i] = i .. chunk\n        end\n\
        local junk = {}\n\
        while ll.GetFreeMemory() > 4096 do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n                break\n            end\n\
            junk[#junk + 1] = b\n        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(ll.DumpList2String, list, \"|\")\n\
            if not ok then\n                refused = refused + 1\n            end\n\
        end\n\
        if ctrl ~= \"a|b\" then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    assert_window(SLUA, "dump-ok", "llDumpList2String");
}

#[test]
fn the_refused_parse_string2list_calls_do_not_grow_the_native_heap() {
    // The rounds take explicit nil separator and spacer lists — the pin's
    // "no list at all" shape (19496-19499) — so a round allocates nothing
    // before the call: with the memory filled to the last refusal the walk
    // itself runs in pure C++ and the first Lua allocation inside the call
    // is the refusal, in either version. A two-argument call would be a
    // missing argument, not a nil one, and the shim's table check refuses
    // it before the walk.
    const SLUA: &[u8] = b"local msgs = {\"parse-ok\", \"parse-refused\", \"parse-ctrl\"}\n\
        local ctrl = ll.ParseString2List(\"a,,b\", {\",\"}, nil)\n\
        local src = string.rep(\"a\", 8192)\n\
        local junk = {}\n\
        while true do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n                break\n            end\n\
            junk[#junk + 1] = b\n        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(ll.ParseString2List, src, nil, nil)\n\
            if not ok then\n                refused = refused + 1\n            end\n\
        end\n\
        local n = 0\n\
        if #ctrl == 2 then\n            n = 1\n        end\n\
        if n ~= 1 then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    assert_window(SLUA, "parse-ok", "llParseString2List");
}

#[test]
fn the_refused_parse_string_keep_nulls_calls_do_not_grow_the_native_heap() {
    const SLUA: &[u8] = b"local msgs = {\"keep-ok\", \"keep-refused\", \"keep-ctrl\"}\n\
        local ctrl = llcompat.ParseStringKeepNulls(\"a,,b\", {\",\"}, nil)\n\
        local src = string.rep(\"a\", 8192)\n\
        local junk = {}\n\
        while true do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n                break\n            end\n\
            junk[#junk + 1] = b\n        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(llcompat.ParseStringKeepNulls, src, nil, nil)\n\
            if not ok then\n                refused = refused + 1\n            end\n\
        end\n\
        local n = 0\n\
        if #ctrl == 3 and ctrl[2] == \"\" then\n            n = 1\n        end\n\
        if n ~= 1 then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    assert_window(SLUA, "keep-ok", "llParseStringKeepNulls");
}

#[test]
fn the_refused_csv2list_calls_do_not_grow_the_native_heap() {
    const SLUA: &[u8] = b"local msgs = {\"c2l-ok\", \"c2l-refused\", \"c2l-ctrl\"}\n\
        local ctrl = ll.CSV2List(\"a, b\")\n\
        local src = string.rep(\"a,\", 2048)\n\
        local junk = {}\n\
        while true do\n\
            local ok, b = pcall(buffer.create, 64)\n\
            if not ok then\n                break\n            end\n\
            junk[#junk + 1] = b\n        end\n\
        local refused = 0\n\
        for i = 1, 4000 do\n\
            local ok = pcall(ll.CSV2List, src)\n\
            if not ok then\n                refused = refused + 1\n            end\n\
        end\n\
        local n = 0\n\
        if #ctrl == 2 and ctrl[2] == \"b\" then\n            n = 1\n        end\n\
        if n ~= 1 then\n\
            ll.Say(0, msgs[3])\n\
        elseif refused ~= 4000 then\n\
            ll.Say(0, msgs[2])\n\
        else\n\
            ll.Say(0, msgs[1])\n\
        end";
    assert_window(SLUA, "c2l-ok", "llCSV2List");
}
