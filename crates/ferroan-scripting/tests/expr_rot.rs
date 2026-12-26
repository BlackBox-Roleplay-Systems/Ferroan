// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.F1.4 rotation cases (Q338) against the Phlox recording. The
//! recording is `fixtures/script-oracle/rot-first.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the pin: every case said
//! with `llSay` on channel 0, the case name and the five-digit vector or
//! rotation text of `(string)(expr)`. Each case is replayed here on the
//! Ferroan engine with the same name and expression, and the said text must
//! match the recording byte for byte. `rot-first.lsl` is the script the recording
//! is of, and `rot-first-cases.txt` the name and expression of every line, both
//! from the tool's one case list.
//!
//! `fixtures/script-oracle/rot-first-bits-sse41.txt` and `rot-first-bits-scalar.txt`
//! carry the same eight functions at the bit level, one per arithmetic path
//! the pin's `Sse41.IsSupported` branch decides, taken the way `expr-bits.txt`
//! takes the math family: direct calls to the pinned Phlox methods, every
//! component's float32 bits. The five-digit said text cannot see a one-ulp
//! difference, so those files are what make the port's summation orders and
//! its divide-versus-reciprocal normalize checkable on both paths, and they
//! are what pin the `-0` X angle of the three cases the summed text hides.
//! The bits tests run here and in `expr_rot_scalar.rs`, which forces the
//! scalar path so one host exercises both recordings.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "rot_harness/mod.rs"]
mod rot_harness;

use std::sync::mpsc;

use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, RegionNote, RegionSink, ScriptThread, StartRouting,
};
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
        "the hex in rot-first.txt has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The routing a region-start test hands the script thread, as the crate's own
/// region-start tests do: no stored choice, on a region with the shipped ini's
/// layout (Phlox the default, both engines loaded, no saved state). The source
/// carries no `//YEngine:` header, so the start stays on Phlox.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The probe answers the host's CPU independently of the replays (Q338
/// review). The bits replays compare the recording of whichever path
/// `rotation_arithmetic` answers, so a probe that answered the wrong way
/// would still pass them; this check reads the same CPUID bit through
/// `is_x86_feature_detected!` and holds the probe to it on every x86-64
/// target. It is what catches the MSVC x64 build: MSVC defines `_M_X64`
/// and not `_M_IX86` there, and a probe gated on `_M_IX86` alone ran the
/// x64 build scalar while the pinned C# on the same CPU took its SSE4.1
/// branch — the review's `llRot2Fwd(<0.1, -0.87, 0.38, 0.29>)`, a ulp
/// apart between the two branches. The windows-latest CI job runs it.
#[cfg(target_arch = "x86_64")]
#[test]
fn the_rotation_probe_answers_the_hosts_sse41() {
    use std::arch::is_x86_feature_detected;
    let host = ferroan_scripting::rotation_arithmetic();
    if is_x86_feature_detected!("sse4.1") {
        assert_eq!(
            host,
            ferroan_scripting::RotationArithmetic::Sse41,
            "the host's CPU reports SSE4.1 and the port's probe answered {host:?}"
        );
    } else {
        assert_eq!(
            host,
            ferroan_scripting::RotationArithmetic::Scalar,
            "the host's CPU reports no SSE4.1 and the port's probe answered {host:?}"
        );
    }
}

#[test]
fn the_rotation_cases_match_the_phlox_recording() {
    let text = include_str!("../../../fixtures/script-oracle/rot-first.txt");
    let digest = include_str!("../../../fixtures/script-oracle/rot-first.sha256");
    let script = include_str!("../../../fixtures/script-oracle/rot-first.lsl");
    let cases = include_str!("../../../fixtures/script-oracle/rot-first-cases.txt");
    // The recording the comparison is against is checked first: `rot-first.sha256`,
    // written by the oracle beside it (Q432), covers `rot-first.txt` alone, so a
    // hand-edited recording cannot pass as Phlox's own answers.
    assert_eq!(
        sha256_hex(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    // The recording is of this script.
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
                    "rot-first.txt is not the recording at the pin"
                );
            }
            Some("engine") => assert_eq!(
                words.next(),
                Some("InWorldz.Phlox"),
                "rot-first.txt was not recorded on the pinned Phlox engine"
            ),
            Some("script") => script_hash = words.next().map(str::to_owned),
            Some("said") => {
                let channel: i32 = words.next().unwrap().parse().unwrap();
                let bytes = hex_decode(words.next().unwrap());
                assert!(words.next().is_none(), "a said line has extra words");
                said.push((channel, bytes));
            }
            Some("queue") => queue = words.next().and_then(|n| n.parse::<usize>().ok()),
            _ => panic!("unknown line in rot-first.txt: {line}"),
        }
    }
    assert_eq!(
        script_hash.as_deref(),
        Some(sha256_hex(script.as_bytes()).as_str()),
        "rot-first.txt is not the recording of rot-first.lsl"
    );
    assert_eq!(queue, Some(0), "the recording left events in the queue");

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

/// The float32 bits of the twenty-five rotation cases (Q338), through the
/// scheduled entry, compared on Linux x86-64 — the platform the recordings
/// were taken on (the scalar one under QEMU user-mode emulation with the
/// host's glibc, `docs/found/Q338.md`). The platform gate is the recording's,
/// not the answer: which recording applies is the port's runtime arithmetic
/// path, read here from the shim that decides it, so an x86-64 host without
/// SSE4.1 compares the scalar recording and a host with it compares the
/// SSE4.1 one. The scalar path on this host is exercised by
/// `expr_rot_scalar.rs`, which forces it.
///
/// The five-digit said text of `rot-first.txt` cannot see any of this. Reverting
/// the port's quaternion square sum to the other branch's order, or its
/// divide by the square root to the other branch's multiply of a reciprocal,
/// moves a result by an ulp and leaves every said line unchanged, so this is
/// the test that makes those decisions checkable on the host's path. The
/// three `llRot2Euler` cases whose X angle is `-0` also pin that sign here,
/// which the summed text form turns into `+0` and cannot show.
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
    let sse41 = rot_harness::parse(include_str!(
        "../../../fixtures/script-oracle/rot-first-bits-sse41.txt"
    ));
    let scalar = rot_harness::parse(include_str!(
        "../../../fixtures/script-oracle/rot-first-bits-scalar.txt"
    ));
    assert_eq!(
        sse41.arithmetic, "sse41",
        "rot-first-bits-sse41.txt does not record the SSE4.1 path"
    );
    assert_eq!(
        scalar.arithmetic, "scalar",
        "rot-first-bits-scalar.txt does not record the scalar path"
    );
    assert_eq!(
        sse41.cases.len(),
        25,
        "the SSE4.1 recording has the twenty-five cases"
    );
    assert_eq!(
        scalar.cases.len(),
        25,
        "the scalar recording has the twenty-five cases"
    );

    // The shim answers the path the port runs; the recording of that path is
    // the expectation.
    let expected = match ferroan_scripting::rotation_arithmetic() {
        ferroan_scripting::RotationArithmetic::Sse41 => &sse41,
        ferroan_scripting::RotationArithmetic::Scalar => &scalar,
    };

    let mut worker = ScriptThread::start().unwrap();
    let lines = rot_harness::run_bits(&mut worker);
    rot_harness::compare(&lines, expected);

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
        .cases
        .iter()
        .find(|(name, _)| name == "rot2euler_identity")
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
    // The engine does not read the asset; it is the stored item's id, kept
    // apart from every test item id as the crate's own region-start tests keep
    // it (events.rs's `asset` helper).
    let asset = Uuid::from_u128(0x9000_0000_0000_0000_0000_0000_0000_0000 + 0x33801);
    let (tx, _rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let source =
        b"default { state_entry() { llSay(0, \"fwd_identity \" + (string)(llRot2Fwd(<0, 0, 0, 1>))); } }";
    let start = worker
        .region_start(
            item,
            asset,
            source,
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
        )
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
