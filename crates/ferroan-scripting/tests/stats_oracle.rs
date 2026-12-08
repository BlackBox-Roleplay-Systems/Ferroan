// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! P4.F2.4b (Q358), the list statistics and randomize, against the Phlox
//! recording in fixtures/script-oracle/stats.txt. The recording is a real
//! Phlox run at the pin in docs/REFERENCES.md: the verdict script stats.lsl
//! says the nineteen deterministic lines in one llSay on channel 0 — the
//! statistics values are the six-digit text of the float results, and the
//! randomize lines compare the entry type and the length and say whether the
//! chunks came back in order or as a permutation of them. This test runs the
//! same source on the Ferroan engine and compares every line byte for byte;
//! the order a random seed gives is not compared, and neither is any random
//! value.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/stats.txt");
const LSL: &str = include_str!("../../../fixtures/script-oracle/stats.lsl");

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

struct Recording {
    script: String,
    verdicts: Vec<String>,
}

fn parse(text: &str) -> Recording {
    let mut rec = Recording {
        script: String::new(),
        verdicts: Vec::new(),
    };
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") | Some("engine") => {}
            Some("script") => rec.script = words.next().unwrap_or("").to_owned(),
            Some("verdict") => rec.verdicts.push(line["verdict ".len()..].to_owned()),
            _ => panic!("unknown line in stats.txt: {line}"),
        }
    }
    rec
}

/// The nineteen recorded lines, replayed on the Ferroan engine from the same
/// source: every line must match the recording exactly, in order.
#[test]
fn the_list_stats_match_the_phlox_recording() {
    let rec = parse(RECORDING);
    assert_eq!(rec.script, sha256(LSL.as_bytes()), "stats.lsl drifted");
    assert_eq!(
        rec.verdicts.len(),
        19,
        "the recording holds nineteen verdicts"
    );

    // The digest covers default.txt, flood.txt and stats.txt joined.
    let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
    let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
    let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
    assert_eq!(
        sha256(format!("{defaults}{flood}{RECORDING}").as_bytes()),
        digest.trim(),
        "the digest does not cover the three recordings"
    );

    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(LSL.as_bytes(), true)
        .expect("the stats script ran");
    assert_eq!(said.channel, 0, "the stats script did not say on channel 0");
    let message = String::from_utf8(said.message).unwrap();
    let lines: Vec<&str> = message.split('\n').collect();
    assert_eq!(
        lines.len(),
        rec.verdicts.len(),
        "the script said a different number of lines"
    );
    for (got, want) in lines.iter().zip(&rec.verdicts) {
        assert_eq!(
            *got,
            want.as_str(),
            "a verdict line differs from the recording"
        );
    }
    worker.stop().unwrap();
}

/// The same two functions in SLua mode, on the `ll` and `llcompat` tables:
/// the mean of an integer and a float list, the harmonic mean of [2, 4]
/// through operation 100, and a non-dividing randomize that leaves the order.
/// The verdict words are computed in the script with a tolerance: an SLua
/// script prints through Luau's own `tostring`, not the pin's six-digit cast,
/// so no float text is compared here.
#[test]
fn the_slua_mode_functions_answer_the_same_values() {
    const SLUA: &[u8] = b"local stats = ll.ListStatistics(3, {3, 1, 4, 1.5, 2})\n\
        local compat = llcompat.ListStatistics(100, {2, 4})\n\
        local r = ll.ListRandomize({10, 20, 30, 40, 50}, 3)\n\
        local same = #r == 5 and r[1] == 10 and r[2] == 20 and r[3] == 30 and r[4] == 40 and r[5] == 50\n\
        local hop = math.abs(compat - 2.6666667) < 0.0001\n\
        if math.abs(stats - 2.3) < 0.0001 and same and hop then\n\
            ll.Say(0, \"slua-ok\")\n\
        else\n\
            ll.Say(0, \"slua-bad \" .. tostring(stats) .. \" \" .. tostring(compat) .. \" \" .. tostring(same))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker.run_script(SLUA, false).expect("the SLua script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "slua-ok", "the SLua-mode answers differ");
    worker.stop().unwrap();
}

/// The parser and the zero forms the recording does not carry. The expected
/// values are anchored in compiled .NET, not in a Ferroan round trip: the
/// string forms are the .NET 10 probe under the culture the harness runs,
/// recorded case by case in docs/found/Q358.md ("2.5" parses, "1e3" is 1000,
/// "  +1,234.56e-7  " is 0.000123456, ".5" and "5." and "1,234" parse, "NaN"
/// parses and sums to NaN, a zero element makes the harmonic mean 0), and the
/// empty and no-number lists are 0 as the pin's body returns (16403 and
/// 16407). The six-digit text is the engine's own cast, the same one the
/// recording compares.
#[test]
fn the_parser_forms_match_the_net_probe() {
    const SOURCE: &[u8] = b"default\n\
        {\n\
            state_entry()\n\
            {\n\
                string verdicts = \"\";\n\
                verdicts = verdicts + \"pfraction \" + (string)llListStatistics(LIST_STAT_SUM, [\"2.5\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pexponent \" + (string)llListStatistics(LIST_STAT_SUM, [\"1e3\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pcompound \" + (string)llListStatistics(LIST_STAT_SUM, [\"  +1,234.56e-7  \"]) + \"\\n\";\n\
                verdicts = verdicts + \"pleaddot \" + (string)llListStatistics(LIST_STAT_SUM, [\".5\"]) + \"\\n\";\n\
                verdicts = verdicts + \"ptrailingdot \" + (string)llListStatistics(LIST_STAT_SUM, [\"5.\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pcomma \" + (string)llListStatistics(LIST_STAT_SUM, [\"1,234\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pnansum \" + (string)llListStatistics(LIST_STAT_MEAN, [\"NaN\", 2]) + \"\\n\";\n\
                verdicts = verdicts + \"pzeroharmonic \" + (string)llListStatistics(100, [0, 2]) + \"\\n\";\n\
                verdicts = verdicts + \"pnonumbers \" + (string)llListStatistics(LIST_STAT_SUM, [\"abc\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pempty \" + (string)llListStatistics(LIST_STAT_SUM, []);\n\
                llSay(0, verdicts);\n\
            }\n\
        }";
    const EXPECTED: &str = "pfraction 2.500000\n\
        pexponent 1000.000000\n\
        pcompound 0.000123\n\
        pleaddot 0.500000\n\
        ptrailingdot 5.000000\n\
        pcomma 1234.000000\n\
        pnansum NaN\n\
        pzeroharmonic 0.000000\n\
        pnonumbers 0.000000\n\
        pempty 0.000000";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SOURCE, true)
        .expect("the parser script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, EXPECTED,
        "the parser answers differ from the probe"
    );
    worker.stop().unwrap();
}

/// The randomize lines hold for every seed: a stride that does not divide
/// leaves the order, and a stride that divides comes back as a permutation of
/// the chunks with the type and the length exact. The seed is Ferroan's own
/// stream, so the runs below draw new orders every time.
#[test]
fn the_randomize_verdicts_hold_for_every_seed() {
    let mut worker = ScriptThread::start().unwrap();
    for round in 0..25 {
        let (said, _) = worker
            .run_script(LSL.as_bytes(), true)
            .expect("the stats script ran");
        let message = String::from_utf8(said.message).unwrap();
        let lines: Vec<&str> = message.split('\n').collect();
        assert_eq!(
            lines.len(),
            19,
            "round {round} said a different number of lines"
        );
        assert_eq!(
            lines[17], "rand.nondiv int 5 same",
            "round {round}: the non-dividing run changed order"
        );
        assert_eq!(
            lines[18], "rand.div int 6 perm",
            "round {round}: the dividing run lost the permutation"
        );
    }
    worker.stop().unwrap();
}
