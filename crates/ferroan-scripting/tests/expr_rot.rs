// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The P4.F1.4 rotation cases (Q338) against the Phlox recording. The
//! recording is `fixtures/script-oracle/rot.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the pin: every case said
//! with `llSay` on channel 0, the case name and the five-digit vector or
//! rotation text of `(string)(expr)`. Each case is replayed here on the
//! Ferroan engine with the same name and expression, and the said text must
//! match the recording byte for byte. `rot.lsl` is the script the recording
//! is of, and `rot-cases.txt` the name and expression of every line, both
//! from the tool's one case list.
//!
//! `fixtures/script-oracle/rot-bits.txt` carries the same eight functions at
//! the bit level, taken the way `expr-bits.txt` takes the math family: direct
//! calls to the pinned Phlox methods, every component's float32 bits. The
//! five-digit said text cannot see a one-ulp difference, so that file is what
//! makes the port's summation orders and its divide-not-reciprocal normalize
//! checkable, and it is what pins the `-0` X angle of the three cases the
//! summed text hides. Both tests run here.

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
        "the hex in rot.txt has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_rotation_cases_match_the_phlox_recording() {
    let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
    let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
    let expr = include_str!("../../../fixtures/script-oracle/expr.txt");
    let reset = include_str!("../../../fixtures/script-oracle/reset.txt");
    let text = include_str!("../../../fixtures/script-oracle/rot.txt");
    let script = include_str!("../../../fixtures/script-oracle/rot.lsl");
    let cases = include_str!("../../../fixtures/script-oracle/rot-cases.txt");
    let digest = include_str!("../../../fixtures/script-oracle/digest.txt");

    // The recording is of this script, and the digest covers all five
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
                    "rot.txt is not the recording at the pin"
                );
            }
            Some("engine") => assert_eq!(
                words.next(),
                Some("InWorldz.Phlox"),
                "rot.txt was not recorded on the pinned Phlox engine"
            ),
            Some("script") => script_hash = words.next().map(str::to_owned),
            Some("said") => {
                let channel: i32 = words.next().unwrap().parse().unwrap();
                let bytes = hex_decode(words.next().unwrap());
                assert!(words.next().is_none(), "a said line has extra words");
                said.push((channel, bytes));
            }
            Some("queue") => queue = words.next().and_then(|n| n.parse::<usize>().ok()),
            _ => panic!("unknown line in rot.txt: {line}"),
        }
    }
    assert_eq!(
        script_hash.as_deref(),
        Some(sha256_hex(script.as_bytes()).as_str()),
        "rot.txt is not the recording of rot.lsl"
    );
    assert_eq!(queue, Some(0), "the recording left events in the queue");
    assert_eq!(
        sha256_hex(format!("{defaults}{flood}{expr}{reset}{text}").as_bytes()),
        digest.trim(),
        "the digest does not cover the five recordings"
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

/// The float32 bits of the twenty-two rotation cases (Q338), through the
/// scheduled entry, compared on Linux x86-64 — the platform the review
/// compares bits on and the platform `rot-bits.txt` was taken on. The
/// recording holds the bits the pinned Phlox methods return
/// (`tools/script-oracle`, direct calls at the pin).
///
/// The five-digit said text of `rot.txt` cannot see any of this. Reverting
/// the port's pairwise quaternion square sum to a left-to-right one, or its
/// divide by the square root to a multiply of a reciprocal, moves a result by
/// an ulp and leaves every said line unchanged, so this is the test that makes
/// those two decisions checkable. The three `llRot2Euler` cases whose X angle
/// is `-0` also pin that sign here, which the summed text form turns into `+0`
/// and cannot show.
///
/// The run also answers the other half of the Q338 review: the scheduled entry
/// installs the eight (`populate_print`, beside `populate_say`), so this
/// `begin_script`/`resume_script` script resolves them where the default
/// script does, the `run_quanta` slice at the end reads the same eight
/// through the other quanta entry point, and both builtin tables carry them.
/// The script builds its inputs with the engine's own `quaternion.create` and
/// `vector.create` and reads each result component with `string.pack(">f",
/// ...)`, the engine's four-byte float, which narrows with the same `(float)`
/// cast `luaSL_pushquaternion` and `lua_pushvector` applied.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn the_scheduled_script_rotation_bits_match_the_pinned_methods() {
    let recording = include_str!("../../../fixtures/script-oracle/rot-bits.txt");
    let mut expected: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in recording.lines() {
        if let Some(revision) = line.strip_prefix("pin ") {
            assert_eq!(
                revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
                "the bits recording is not of the pin"
            );
            continue;
        }
        let mut words = line.split(' ');
        let name = words.next().unwrap();
        let bits: Vec<&str> = words.by_ref().collect();
        assert!(
            words.next().is_none(),
            "a bits line has extra words: {line}"
        );
        assert!(
            matches!(bits.len(), 3 | 4),
            "a bits line has neither three nor four components: {line}"
        );
        expected.push((name, bits));
    }
    assert_eq!(
        expected.len(),
        22,
        "the bits recording has the twenty-two cases"
    );

    // The engine's Luau globals build the inputs and read the components
    // back; `ll` and `llcompat` each carry the eight, so every case runs in
    // both tables.
    let source = r#"local function hex(bytes)
    local out = {}
    for i = 1, #bytes do
        out[#out + 1] = string.format("%02x", string.byte(bytes, i))
    end
    return table.concat(out)
end
local function f(value)
    return hex(string.pack(">f", value))
end
local function vec(v)
    return f(v.x) .. " " .. f(v.y) .. " " .. f(v.z)
end
local function quat(q)
    return f(q.x) .. " " .. f(q.y) .. " " .. f(q.z) .. " " .. f(q.s)
end
local function vec3(x, y, z)
    return vector.create(x, y, z)
end
local ZERO = vec3(0, 0, 0)
local UP_Y = vec3(0, 1, 0)
local UP_Z = vec3(0, 0, 1)
local SQ2 = 0.7071067811865476
local PI_2 = 1.5707963267948966
local cases = {
    { "rot2euler_zero_quat", function(T) return vec(T.Rot2Euler(quaternion.create(0, 0, 0, 0))) end },
    { "rot2euler_identity", function(T) return vec(T.Rot2Euler(quaternion.create(0, 0, 0, 1))) end },
    { "rot2euler_z90", function(T) return vec(T.Rot2Euler(quaternion.create(0, 0, SQ2, SQ2))) end },
    { "rot2euler_180diag", function(T) return vec(T.Rot2Euler(quaternion.create(SQ2, SQ2, 0, 0))) end },
    { "rot2euler_m0", function(T) return vec(T.Rot2Euler(quaternion.create(0.5, 0.5, 0, 0))) end },
    { "rot2euler_x90", function(T)
        return vec(T.Rot2Euler(T.Euler2Rot(vector.create(PI_2, 0, 0))))
    end },
    { "rot2fwd_scaled", function(T) return vec(T.Rot2Fwd(quaternion.create(0.3, -0.4, 0.15, 0.86))) end },
    { "rot2left_z90", function(T) return vec(T.Rot2Left(quaternion.create(0, 0, SQ2, SQ2))) end },
    { "rot2up_identity", function(T) return vec(T.Rot2Up(quaternion.create(0, 0, 0, 1))) end },
    { "rotbetween_zero_pair", function(T) return quat(T.RotBetween(ZERO, ZERO)) end },
    { "rotbetween_parallel", function(T) return quat(T.RotBetween(vec3(1, 0, 0), vec3(2, 0, 0))) end },
    { "rotbetween_generic", function(T) return quat(T.RotBetween(vec3(1, 2, 3), vec3(-0.5, 0.25, 2))) end },
    { "euler2rot_z90", function(T) return quat(T.Euler2Rot(vec3(0, 0, PI_2))) end },
    { "euler2rot_generic", function(T) return quat(T.Euler2Rot(vec3(0.3, -1.1, 2.2))) end },
    { "euler2rot_pairwise", function(T) return quat(T.Euler2Rot(vec3(0.12621915340423584, 0.9259252548217773, -0.0014971954515203834))) end },
    { "euler2rot_reciprocal", function(T) return quat(T.Euler2Rot(vec3(1.0158886909484863, 0.7627138495445251, -2.2605390548706055))) end },
    { "axes2rot_scaled", function(T) return quat(T.Axes2Rot(vec3(2, 0, 0), UP_Y, UP_Z)) end },
    { "axes2rot_xbranch", function(T) return quat(T.Axes2Rot(vec3(0.9, 0, 0), vec3(0, -0.5, 0), vec3(0, 0, -0.5))) end },
    { "axisangle_z90", function(T) return quat(T.AxisAngle2Rot(vec3(0, 0, 1), PI_2)) end },
    { "axisangle_zero_axis", function(T) return quat(T.AxisAngle2Rot(ZERO, PI_2)) end },
    { "axisangle_pairwise", function(T) return quat(T.AxisAngle2Rot(vec3(0.8102707266807556, -1.0263676643371582, -0.3743351697921753), PI_2)) end },
    { "axisangle_reciprocal", function(T) return quat(T.AxisAngle2Rot(vec3(-3.664957284927368, 3.8575472831726074, 3.718062162399292), PI_2)) end },
}
for _, tbl in ipairs({ "ll", "llcompat" }) do
    local api = _G[tbl]
    for _, case in ipairs(cases) do
        print(tbl .. " " .. case[1] .. " " .. case[2](api))
    end
end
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
    assert_eq!(
        lines.len(),
        expected.len() * 2,
        "printed: {:?}",
        slice.printed
    );
    for (line, (name, bits)) in lines.iter().zip(expected.iter()) {
        let mut words = line.split(' ');
        let table = words.next().unwrap();
        assert!(
            table == "ll" || table == "llcompat",
            "a printed line does not name a builtin table: {line}"
        );
        assert_eq!(
            words.next(),
            Some(*name),
            "the script did not print {name} in that order: {line}"
        );
        let got: Vec<&str> = words.by_ref().collect();
        assert!(
            words.next().is_none(),
            "a printed line has extra words: {line}"
        );
        assert_eq!(
            got, *bits,
            "case {name} through {table}: the scheduled script's bits differ from the pinned methods"
        );
    }

    // The other quanta entry point reads the same eight. `run_quanta` and
    // `begin_script` build their environment in the same `populate_print`.
    let once = r#"
local function hex(bytes)
    local out = {}
    for i = 1, #bytes do
        out[#out + 1] = string.format("%02x", string.byte(bytes, i))
    end
    return table.concat(out)
end
local e = ll.Rot2Euler(quaternion.create(0, 0, 0, 1))
print(hex(string.pack(">f", e.x)) .. " " .. hex(string.pack(">f", e.y)) .. " "
    .. hex(string.pack(">f", e.z)))
"#;
    let run = worker.run_quanta(once.as_bytes(), 0.001, 1.0).unwrap();
    assert_eq!(
        run.first_status, 0,
        "the quanta slice did not finish: {:?}",
        run.printed
    );
    let recorded = expected
        .iter()
        .find(|(name, _)| *name == "rot2euler_identity")
        .map(|(_, bits)| bits.join(" "))
        .expect("the recording holds rot2euler_identity");
    assert_eq!(
        run.printed.trim(),
        recorded,
        "run_quanta reads a different answer"
    );
    worker.stop().unwrap();
}

/// The region-start entry sees the same eight (Q338): Q235's fresh region
/// start runs user LSL from the prim's inventory item, and the install the
/// scheduled-entry fix recorded covers it — the engine declares the eight
/// in builtins.txt but implements none, so a setup that dropped them leaves
/// the call with no implementation to reach. The recording's fwd_identity
/// text is the answer.
#[test]
fn a_region_start_sees_the_phlox_rotations() {
    let mut worker = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x33801);
    let (tx, _rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let source =
        b"default { state_entry() { llSay(0, \"fwd_identity \" + (string)(llRot2Fwd(<0, 0, 0, 1>))); } }";
    let start = worker
        .region_start(item, source, CHANGED_REGION_START, true, sink)
        .unwrap();
    assert!(start.finished, "the region start did not finish");
    assert!(start.ran_state_entry, "state_entry did not run");
    assert_eq!(start.says.len(), 1, "says: {:?}", start.says);
    assert_eq!(start.says[0].channel, 0, "the say is not on channel 0");
    assert_eq!(
        start.says[0].message, b"fwd_identity <1.00000, 0.00000, 0.00000>",
        "llRot2Fwd is not the recording's fwd_identity text"
    );
    worker.stop().unwrap();
}
