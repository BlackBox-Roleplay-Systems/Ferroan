// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The P4.F1.1 math cases (Q335) against the Phlox recording. The recording
//! is `fixtures/script-oracle/expr.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the pin: every case said with `llSay` on
//! channel 0, the case name and the six-digit text of `(string)(expr)`. Each
//! case is replayed here on the Ferroan engine with the same name and
//! expression, and the said text must match the recording byte for byte.
//! `expr.lsl` is the script the recording is of, and `expr-cases.txt` the
//! name and expression of every line, both from the tool's one case list.
//!
//! Two later tests cover the review's two fixes on the scheduled entry
//! (`begin_script`, the quanta setup both quanta entry points share): the
//! recorded `-Infinity` and `1` values a scheduled script must see, and the
//! float32 bits of the twelve cases the reviews name — the eight
//! out-of-domain and infinity cases, the two NaN-argument cases and the two
//! pi/2 pole cases the said text reaches only through arithmetic — against
//! `fixtures/script-oracle/expr-bits.txt`, the bits the pinned Phlox methods
//! return, compared on the platform the review names.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc;

use ferroan_scripting::{CHANGED_REGION_START, RegionNote, RegionSink, ScriptThread};
use uuid::Uuid;

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in expr.txt has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_math_cases_match_the_phlox_recording() {
    let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
    let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
    let text = include_str!("../../../fixtures/script-oracle/expr.txt");
    let strings = include_str!("../../../fixtures/script-oracle/strings.txt");
    let overflow = include_str!("../../../fixtures/script-oracle/overflow.txt");
    let reset = include_str!("../../../fixtures/script-oracle/reset.txt");
    let permissions = include_str!("../../../fixtures/script-oracle/permissions.txt");
    let int = include_str!("../../../fixtures/script-oracle/int.txt");
    let int_kill = include_str!("../../../fixtures/script-oracle/int-kill.txt");
    let parse = include_str!("../../../fixtures/script-oracle/parsestring2list.txt");
    let min_delay = include_str!("../../../fixtures/script-oracle/mindelay.txt");
    let timers = include_str!("../../../fixtures/script-oracle/timers.txt");
    let script = include_str!("../../../fixtures/script-oracle/expr.lsl");
    let cases = include_str!("../../../fixtures/script-oracle/expr-cases.txt");
    let digest = include_str!("../../../fixtures/script-oracle/digest.txt");

    // The recording is of this script, and the digest covers all twelve
    // recordings.
    let mut script_hash: Option<String> = None;
    let mut queue: Option<usize> = None;
    let mut said: Vec<(i32, Vec<u8>)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
                    "expr.txt is not the recording at the pin"
                );
            }
            Some("engine") => assert_eq!(
                words.next(),
                Some("InWorldz.Phlox"),
                "expr.txt was not recorded on the pinned Phlox engine"
            ),
            Some("script") => script_hash = words.next().map(str::to_owned),
            Some("said") => {
                let channel: i32 = words.next().unwrap().parse().unwrap();
                let bytes = hex_decode(words.next().unwrap());
                assert!(words.next().is_none(), "a said line has extra words");
                said.push((channel, bytes));
            }
            Some("queue") => queue = words.next().and_then(|n| n.parse::<usize>().ok()),
            _ => panic!("unknown line in expr.txt: {line}"),
        }
    }
    assert_eq!(
        script_hash.as_deref(),
        Some(sha256_hex(script.as_bytes()).as_str()),
        "expr.txt is not the recording of expr.lsl"
    );
    assert_eq!(queue, Some(0), "the recording left events in the queue");
    assert_eq!(
        format!(
            "{}\n",
            sha256_hex(
                format!(
                    "{defaults}{flood}{text}{strings}{overflow}{reset}{permissions}{int}{int_kill}{parse}{min_delay}{timers}"
                )
                .as_bytes(),
            )
        ),
        digest,
        "the digest does not cover the twelve recordings"
    );

    let case_lines: Vec<(&str, &str)> = cases
        .lines()
        .map(|line| {
            line.split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"))
        })
        .collect();
    assert_eq!(case_lines.len(), said.len(), "one recording line per case");
    assert!(!case_lines.is_empty());

    // Replay every case on the Ferroan engine and read the text back.
    let mut worker = ScriptThread::start().unwrap();
    for (index, (name, expr)) in case_lines.iter().enumerate() {
        let source =
            format!("default{{state_entry(){{llSay(0, \"{name} \" + (string)({expr}));}}}}");
        let (run, _) = worker.run_script(source.as_bytes(), true).unwrap();
        assert_eq!(run.channel, 0, "case {name} did not say on channel 0");
        assert_eq!(
            run.message,
            said[index].1,
            "case {name}: Ferroan says {:?}, the Phlox recording says {:?}",
            String::from_utf8_lossy(&run.message),
            String::from_utf8_lossy(&said[index].1)
        );
    }
    worker.stop().unwrap();
}

/// The review's two scheduled-entry values (Q335). The recording says
/// `llLog(0)` is `-Infinity` (`expr.txt` line 40, `log_zero`) and
/// `llPow(-1, +inf)` is `1` (`expr.txt` line 30, `pow_neg1_inf`,
/// `1.000000`). The stock builtins say `0` and `NaN` there. A scheduled
/// script — `begin_script`, the quanta setup both quanta entry points
/// share — must resolve the twelve through the same replacements the
/// default-script run installs, in both builtin tables: the engine
/// installs the twelve in `ll` and `llcompat` alike, and the stock
/// `llcompat` builtins say `0` and `nan` for these two, so dropping the
/// second registration would leave every other test green while
/// `llcompat` scripts kept the differing builtins.
#[test]
fn a_scheduled_script_sees_the_phlox_math() {
    let mut worker = ScriptThread::start().unwrap();
    // The engine's `print` records only strings, so the values go through
    // `tostring`. One quanta of window carries the four prints; the loop
    // still resumes a window that comes back preempted.
    let source = b"print(tostring(ll.Log(0)))\n\
                   print(tostring(ll.Pow(-1, math.huge)))\n\
                   print(tostring(llcompat.Log(0)))\n\
                   print(tostring(llcompat.Pow(-1, math.huge)))\n";
    let mut slice = worker.begin_script(1, source, 0.001, 1.0).unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 64 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the script did not finish: {}",
        slice.printed
    );
    let lines: Vec<&str> = slice.printed.lines().collect();
    assert_eq!(lines.len(), 4, "printed: {:?}", slice.printed);
    // Luau prints -Infinity as "-inf"; the stock builtin would print "0".
    assert_eq!(lines[0], "-inf", "ll.Log(0) is not the recorded -Infinity");
    // Luau prints 1 as "1"; the stock builtin would print "nan".
    assert_eq!(lines[1], "1", "ll.Pow(-1, math.huge) is not the recorded 1");
    // The same two values through the llcompat table: the stock builtin
    // would print "0" and "nan" there.
    assert_eq!(
        lines[2], "-inf",
        "llcompat.Log(0) is not the recorded -Infinity"
    );
    assert_eq!(
        lines[3], "1",
        "llcompat.Pow(-1, math.huge) is not the recorded 1"
    );
    worker.stop().unwrap();
}

/// The second quanta entry point sees the same twelve (Q335): run_quanta
/// builds its environment from the same populate_print setup as the
/// scheduled sessions, so a quanta run observes the install too.
#[test]
fn a_quanta_script_sees_the_phlox_math() {
    let mut worker = ScriptThread::start().unwrap();
    // The engine's `print` records only strings, so the values go through
    // `tostring`. The script neither sleeps nor shouts, so the first
    // resume finishes the slice.
    let source = b"print(tostring(ll.Log(0)))\n\
                   print(tostring(ll.Pow(-1, math.huge)))\n\
                   print(tostring(llcompat.Log(0)))\n\
                   print(tostring(llcompat.Pow(-1, math.huge)))\n";
    let run = worker.run_quanta(source, 0.001, 1.0).unwrap();
    assert_eq!(
        run.first_status, 0,
        "the script did not finish: {}",
        run.printed
    );
    let lines: Vec<&str> = run.printed.lines().collect();
    assert_eq!(lines.len(), 4, "printed: {:?}", run.printed);
    // Luau prints -Infinity as "-inf"; the stock builtin would print "0".
    assert_eq!(lines[0], "-inf", "ll.Log(0) is not the recorded -Infinity");
    // Luau prints 1 as "1"; the stock builtin would print "nan".
    assert_eq!(lines[1], "1", "ll.Pow(-1, math.huge) is not the recorded 1");
    // The same two values through the llcompat table: the stock builtin
    // would print "0" and "nan" there.
    assert_eq!(
        lines[2], "-inf",
        "llcompat.Log(0) is not the recorded -Infinity"
    );
    assert_eq!(
        lines[3], "1",
        "llcompat.Pow(-1, math.huge) is not the recorded 1"
    );
    worker.stop().unwrap();
}

/// The region-start entry sees the same twelve (Q335): Q235's fresh region
/// start runs user LSL from the prim's inventory item, and the rule the
/// scheduled-entry fix recorded covers it — a future entry point that runs
/// user LSL installs the twelve. The stock builtin would say `0` where the
/// recording's log_zero says -Infinity.
#[test]
fn a_region_start_sees_the_phlox_math() {
    let mut worker = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x33501);
    // The asset key the region start carries; this test is about the math
    // install, so a distinct id answers it.
    let asset = Uuid::from_u128(0x33502);
    let (tx, _rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let source = b"default { state_entry() { llSay(0, \"log_zero \" + (string)(llLog(0.0))); } }";
    let start = worker
        .region_start(item, asset, source, CHANGED_REGION_START, true, sink)
        .unwrap();
    assert!(start.finished, "the region start did not finish");
    assert!(start.ran_state_entry, "state_entry did not run");
    assert_eq!(start.says.len(), 1, "says: {:?}", start.says);
    assert_eq!(start.says[0].channel, 0, "the say is not on channel 0");
    assert_eq!(
        start.says[0].message, b"log_zero -Infinity",
        "llLog(0.0) is not the recorded -Infinity; the stock builtin says 0"
    );
    worker.stop().unwrap();
}

/// The float32 bits of the twelve cases the reviews name (Q335), through
/// the scheduled entry, compared on Linux x86-64 — the platform the review
/// compares bits on and the platform `expr-bits.txt` was taken on. The
/// recording holds the bits the pinned Phlox methods return
/// (`tools/script-oracle`, direct calls at the pin): `llSqrt(-1)` is the
/// sign-set NaN `0xffc00000`, and `llLog` and `llLog10` keep the sign of a
/// sign-set NaN argument, so a substituted positive NaN would pass the text
/// recording but differ from the pin. `log_neg` is recorded as `nan`: the
/// sign of `llLog(-1)`'s NaN is the .NET build's (the glibc `log` symbol
/// version it binds), not the pin's, so only NaN-ness is compared. The two
/// pi/2 pole cases pin `llCos` and `llTan` by value: their said text reaches
/// the two functions only through the arithmetic forms the engine's
/// `(string)` cast forces (docs/found/Q335.md), so a regression that moves
/// the pole results inside the invisible band of those forms would otherwise
/// pass. The script packs each result with `string.pack(">f", ...)`, the
/// engine's four-byte float, which narrows with the same `(float)` cast
/// `luaSL_pushfloat` applied, and prints the bytes as hex because the print
/// record must stay UTF-8 and the engine's `print` records only strings.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn the_scheduled_script_float_bits_match_the_pinned_methods() {
    let recording = include_str!("../../../fixtures/script-oracle/expr-bits.txt");
    let mut expected: Vec<(&str, &str)> = Vec::new();
    for line in recording.lines() {
        if let Some(revision) = line.strip_prefix("pin ") {
            assert_eq!(
                revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
                "the bits recording is not of the pin"
            );
            continue;
        }
        if let Some(platform) = line.strip_prefix("platform ") {
            assert_eq!(
                platform, "linux-x86_64",
                "the bits recording is not of this platform"
            );
            continue;
        }
        let mut words = line.split(' ');
        let name = words.next().unwrap();
        let bits = words.next().unwrap();
        assert!(
            words.next().is_none(),
            "a bits line has extra words: {line}"
        );
        expected.push((name, bits));
    }
    assert_eq!(
        expected.len(),
        12,
        "the bits recording has the twelve cases"
    );

    let source = r#"
local function hexbytes(s)
    local out = {}
    for i = 1, #s do
        out[#out + 1] = string.format("%02x", string.byte(s, i))
    end
    return table.concat(out)
end
local function bits(v)
    return hexbytes(string.pack(">f", v))
end
print("sqrt_neg " .. bits(ll.Sqrt(-1)))
print("log_neg " .. bits(ll.Log(-1)))
print("log10_neg " .. bits(ll.Log10(-1)))
print("acos_out " .. bits(ll.Acos(2)))
print("asin_out " .. bits(ll.Asin(-2)))
print("log_zero " .. bits(ll.Log(0)))
local signset_nan = string.unpack(">f", "\255\192\0\0")
print("log_nan " .. bits(ll.Log(signset_nan)))
print("log10_nan " .. bits(ll.Log10(signset_nan)))
print("pow_neg1_inf " .. bits(ll.Pow(-1, math.huge)))
print("pow_neg1_ninf " .. bits(ll.Pow(-1, -math.huge)))
print("cos_pi2 " .. bits(ll.Cos(1.5707963267948966)))
print("tan_pi2 " .. bits(ll.Tan(1.5707963267948966)))
"#;
    let mut worker = ScriptThread::start().unwrap();
    let mut slice = worker
        .begin_script(1, source.as_bytes(), 0.001, 1.0)
        .unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 64 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the script did not finish: {}",
        slice.printed
    );
    let lines: Vec<&str> = slice.printed.lines().collect();
    assert_eq!(lines.len(), expected.len(), "printed: {:?}", slice.printed);
    for (line, (name, bits)) in lines.iter().zip(expected.iter()) {
        let mut words = line.split(' ');
        assert_eq!(
            words.next(),
            Some(*name),
            "the script did not print {name} first: {line}"
        );
        let got = words.next();
        if *bits == "nan" {
            let got = got.unwrap_or_default();
            let value = u32::from_str_radix(got, 16)
                .map(f32::from_bits)
                .unwrap_or_else(|_| panic!("case {name}: not hex bits: {line}"));
            assert!(
                value.is_nan(),
                "case {name}: the pinned methods answer a NaN, the scheduled script {got}"
            );
        } else {
            assert_eq!(
                got,
                Some(*bits),
                "case {name}: the scheduled script's bits differ from the pinned methods"
            );
        }
        assert!(
            words.next().is_none(),
            "a printed line has extra words: {line}"
        );
    }
    worker.stop().unwrap();
}
