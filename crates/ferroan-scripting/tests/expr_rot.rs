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

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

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
            Some("pin") | Some("engine") => {}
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
