// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `bot` table routing (Q548, P4.G26.0, D167).
//!
//! The pinned SLua engine is built with `slua-patch/`: the generated
//! declarations of every `bot*` signature Phlox compiles at the pin, and the
//! compiler routing that imports a `bot*` call from the `bot` table under its
//! full name. No `bot*` body is bound on this row, so every declared name
//! answers with the OSSL row's placeholder, and a `bot*` call passes no OSSL
//! gate: none of the pin's 58 bodies calls `OsslCheck` (LSLSystemAPI.cs
//! 18558-22470).
//!
//! The recording is `fixtures/script-oracle/bot.txt`, written by
//! `tools/script-oracle` from the pin's own Phlox compiler: whether it accepts
//! one call of each declared signature, and the cases a wrong declaration or a
//! wrong name shape would answer differently. `bot.sha256` is that file's
//! SHA-256, the per-set digest the oracle tool writes beside every recording
//! (Q432), and `bot-cases.txt` the case names and bodies beside it.
//!
//! The recording holds no runtime answer, because the row binds no body: the
//! pin's `bot*` bodies answer through `IBotManager`, which is Phase 5, and
//! Ferroan answers with the placeholder until Q549 to Q556 bind each one. The
//! three tests below that run a script are Ferroan's own behaviour checks —
//! that the compiled call lands in the `bot` table, that the placeholder
//! answers it, and that the gate does not stop it — and they are the row's
//! stated behaviour, not a comparison with the pin.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, mpsc};
use std::time::Duration;

use ferroan_config::Config;
use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, HostSay, OsslGate, RanEvent, RegionNote,
    RegionSink, ScheduleError, ScriptThread, StartRouting,
};
use uuid::Uuid;

/// The pin the declarations and the recording are of (REFERENCES.md,
/// `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The window that proves nothing more arrived.
const SETTLE: Duration = Duration::from_millis(500);

/// The gate's master switch off, and the text its stop carries.
const DENIAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

fn gate(ini: &str) -> Arc<OsslGate> {
    Arc::new(
        OsslGate::new(&Config::parse(ini).expect("the [OSSL] text parses"))
            .expect("the gate reads"),
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The routing a region-start test hands the script thread, as the
/// script thread's own tests do: no stored choice, on a region with the
/// shipped ini's layout (Phlox the default, both engines loaded, no saved
/// state). Q548's sources carry no `//YEngine:` header, so the routing
/// selects nothing and the start stays on Phlox.
fn test_routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The notes one region start leaves, until the sink is quiet.
fn notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    let mut out = Vec::new();
    let mut wait = WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        out.push(note);
        wait = SETTLE;
    }
    out
}

fn start(
    worker: &ScriptThread,
    item: u128,
    asset: Uuid,
    source: &[u8],
    run: bool,
) -> (Result<(), ScheduleError>, Vec<RegionNote>) {
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let result = worker
        .region_start(
            Uuid::from_u128(item),
            asset,
            source,
            CHANGED_REGION_START,
            run,
            sink,
            test_routing(),
            None,
        )
        .map(|_| ());
    (result, notes(&rx))
}

/// A parcel-paused start whose notes nobody reads: the source is compiled and
/// the session instantiated, nothing runs, and the test wants the compile's
/// answer alone. Dropping the receiver is what keeps this quick — a paused
/// start of a source with no queued event leaves the channel silent, so
/// [`notes`] would spend its whole first wait on each of the 68 cases.
fn start_paused(
    worker: &ScriptThread,
    item: u128,
    asset: Uuid,
    source: &[u8],
) -> Result<(), ScheduleError> {
    let (tx, rx) = mpsc::channel::<RegionNote>();
    drop(rx);
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    worker
        .region_start(
            Uuid::from_u128(item),
            asset,
            source,
            CHANGED_REGION_START,
            false,
            sink,
            test_routing(),
            None,
        )
        .map(|_| ())
}

fn says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// The placeholder's shout for one name, on the channel Phlox's `ShoutError`
/// speaks on.
fn shout(name: &str) -> HostSay {
    HostSay {
        channel: DEBUG_CHANNEL,
        message: format!("Script error: Command not implemented: {name}").into_bytes(),
    }
}

fn said(text: &str) -> HostSay {
    HostSay {
        channel: 0,
        message: text.as_bytes().to_vec(),
    }
}

/// The `bot*` names the build's generated declarations hold, in the order
/// they hold them: one entry per declared signature, which for `bot*` is one
/// per name, since no `bot*` name is overloaded at the pin.
fn declared_bot_names() -> Vec<String> {
    include_str!("../slua-patch/ossl-builtins.txt")
        .lines()
        .filter(|line| !line.starts_with("//") && !line.trim().is_empty())
        .filter_map(|line| {
            let (head, _) = line.split_once('(').expect("a declaration has a (");
            let mut words = head.split_whitespace();
            let _ret = words.next().expect("a declaration has a return type");
            let name = words.next().expect("a declaration has a name");
            assert!(words.next().is_none(), "extra words before the ( in {line}");
            name.starts_with("bot").then(|| name.to_owned())
        })
        .collect()
}

/// `bot.txt`, after checking its digest and the pin.
fn recording() -> Vec<(String, bool)> {
    let text = include_str!("../../../fixtures/script-oracle/bot.txt");
    let digest = include_str!("../../../fixtures/script-oracle/bot.sha256");
    assert_eq!(
        digest.trim(),
        sha256_hex(text.as_bytes()),
        "bot.sha256 is not the digest of bot.txt"
    );
    let mut lines = text.lines();
    let first = lines.next().expect("the recording is not empty");
    let (key, rest) = first
        .split_once(' ')
        .unwrap_or_else(|| panic!("the first line has no value: {first}"));
    assert_eq!(key, "pin", "the recording does not start with its pin");
    assert_eq!(rest, PIN, "bot.txt is not the recording at the pin");
    let mut cases = Vec::new();
    let mut in_section = false;
    for line in lines {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a bot.txt line has no value: {line}"));
        match key {
            "section" => {
                assert!(!in_section, "the recording has a second section");
                assert_eq!(rest, "compile", "the recording's section is {rest}");
                in_section = true;
            }
            "case" => {
                assert!(in_section, "a case line comes before the section");
                let (case, verdict) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a case line has two words: {line}"));
                let compiled = match verdict {
                    "compiled" => true,
                    "refused" => false,
                    other => panic!("unknown verdict {other}"),
                };
                cases.push((case.to_owned(), compiled));
            }
            other => panic!("unknown line in bot.txt: {other}"),
        }
    }
    assert!(in_section, "the recording holds no compile section");
    cases
}

/// Which sources compile, against the pin's compiler: one call of each of the
/// 58 declared `bot*` signatures, and the cases a wrong declaration or a
/// wrong name shape would answer differently — an arity the declaration does
/// not have, a conversion LSL does not allow and one it does, a return type
/// that does not assign, a name the table does not declare, and a name with
/// the `bot` prefix cut. The last two pin a whole-table verdict: the pin's
/// compiler answers against all of `Defaults.cs` `RawMethods`, `os*` and
/// `iw*` included, and a call compiled against a declaration in the wrong
/// table still compiles — `the_bot_table_holds_the_full_names` below pins
/// which table holds the names. Each body compiles on Ferroan exactly when it compiled on
/// Phlox, and each case the pin refused is refused by Ferroan with a parse
/// error on the body's own line.
#[test]
fn the_compile_cases_match_the_phlox_recording() {
    let cases = recording();
    let listed = include_str!("../../../fixtures/script-oracle/bot-cases.txt");
    let bodies: Vec<(&str, &str)> = listed
        .lines()
        .map(|line| line.split_once('\t').expect("a compile line has a tab"))
        .collect();
    assert_eq!(
        bodies.len(),
        cases.len(),
        "bot-cases.txt and bot.txt disagree"
    );
    assert!(
        cases.iter().any(|(_, compiled)| *compiled),
        "every case was refused, so the recording proves nothing"
    );
    assert!(
        cases.iter().any(|(_, compiled)| !*compiled),
        "every case compiled, so the recording proves nothing"
    );
    // The list holds one call of every declared signature, in the order the
    // generated declarations hold them: a row that declared fewer names, or
    // declared one under another name, would have its case refused here or
    // find the list out of step with the declarations.
    let declared = declared_bot_names();
    assert_eq!(declared.len(), 58, "the declarations hold 58 bot names");
    assert!(
        cases.len() > declared.len(),
        "the recording holds no case beyond the 58 declarations"
    );
    let recorded: Vec<&str> = cases.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        &recorded[..declared.len()],
        declared.iter().map(String::as_str).collect::<Vec<_>>(),
        "the case list is not one call of each declared signature, in order"
    );
    // The 58 declared signatures each compiled on the pin. The name list ties
    // the first 58 cases to the declarations by name and order, but nothing
    // else compares their verdicts: a case body whose arity or argument type
    // was wrong would be refused by both compilers and pass as a mutual
    // refusal, and the signature would go unexercised as a call. All 58
    // compiling is what makes the list a list of calls and not of names.
    assert!(
        cases[..declared.len()]
            .iter()
            .all(|(_, compiled)| *compiled),
        "a declared signature's case was refused by the pin, so the recording no longer exercises it as a call"
    );
    let mut worker = ScriptThread::start().unwrap();
    for (index, ((name, body), (case, compiled))) in bodies.iter().zip(&cases).enumerate() {
        assert_eq!(name, case, "the case lists are out of order");
        let source =
            format!("default\n{{\n    state_entry()\n    {{\n        {body}\n    }}\n}}\n");
        let result = start_paused(
            &worker,
            0x5480_1000 + index as u128,
            Uuid::nil(),
            source.as_bytes(),
        );
        if *compiled {
            assert!(
                result.is_ok(),
                "{name}: Phlox compiled it, Ferroan answered {result:?}"
            );
        } else {
            // The refusal must be Ferroan's own parse error, on the case's
            // line (line 5 of the wrapper above), so that no other refusal —
            // a full queue, a memory fault, a stopped thread — can stand in
            // for Phlox's verdict.
            let refused = matches!(
                &result,
                Err(ScheduleError::Engine(message))
                    if message.starts_with(": Parse Errors:\nLine 5: ")
            );
            assert!(
                refused,
                "{name}: Phlox refused it, Ferroan did not refuse it at compile time: {result:?}"
            );
        }
    }
    worker.stop().unwrap();
}

/// The table holds every declared `bot*` name under its full name and none of
/// them under the cut prefix: `bot` holds each declared name as a function,
/// no table holds a `bot*` name with the prefix cut, and neither `ll`, `ossl`
/// nor `iw` holds any of them. The probe runs over every name
/// `declared_bot_names()` returns, not a sample of three: the table is
/// registered by one loop over the generated forms, so a dropped or
/// mis-tabled entry is a name that loop skipped, and a sample cannot see it.
/// This is what the compile recording cannot show — a call compiled against
/// a declaration in the wrong table still compiles.
#[test]
fn the_bot_table_holds_the_full_names() {
    let declared = declared_bot_names();
    assert_eq!(declared.len(), 58, "the declarations hold 58 bot names");
    let mut conditions: Vec<String> = Vec::new();
    for name in &declared {
        conditions.push(format!("type(bot.{name}) == \"function\""));
        conditions.push(format!("ll.{name} == nil"));
        conditions.push(format!("ossl.{name} == nil"));
        conditions.push(format!("iw.{name} == nil"));
    }
    conditions.push("bot.GetOwner == nil".to_owned());
    conditions.push("bot.CreateBot == nil".to_owned());
    conditions.push("ll.GetOwner == nil".to_owned());
    conditions.push("ossl.GetOwner == nil".to_owned());
    let source = format!(
        "local apart = {}\nll.Say(0, if apart then \"apart\" else \"mixed\")\n",
        conditions.join("\nand ")
    );
    let mut worker = ScriptThread::start().unwrap();
    let (say, _) = worker.run_script(source.as_bytes(), false).unwrap();
    assert_eq!(say, said("apart"));
    worker.stop().unwrap();
}

/// A compiled `bot*` call reaches the placeholder in the `bot` table: the
/// shout names the full name, the script goes on, and the call answers the
/// return type's zero. A call imported from another table would not resolve to
/// this entry, so the run would fault instead of answering.
///
/// Both witnesses are names no row has bound, and every row that binds one
/// re-picks them. This pair was `botGetOwner` and `botGetBotTags` until Q549
/// bound `botGetOwner`, one of the nine P4.G26.1 names, and the pin declares
/// only two `bot*` names answering a `key` — `botCreateBot` and `botGetOwner`
/// (`ossl-builtins.txt` 50 and 66) — so with both bound no unbound witness
/// answers a key any more and the pair is an integer and a list. Q347 re-picked
/// this file's sibling pair the same way when it bound `osMatchString`
/// (`ossl_routing.rs`'s `os_and_iw_match_string_reach_their_own_tables`).
#[test]
fn a_bot_call_reaches_the_placeholder() {
    let source = b"default\n{\n    state_entry()\n    {\n\
        llSay(0, \"before\");\n\
        integer tagged = botHasTag(NULL_KEY, \"\");\n\
        list tags = botGetBotTags(NULL_KEY);\n\
        llSay(0, \"after \" + (string)tagged + \" \" + (string)llGetListLength(tags));\n\
    }\n}\n";
    let mut worker = ScriptThread::start().unwrap();
    let (result, notes) = start(&worker, 0x5480_0001, Uuid::nil(), source, true);
    result.unwrap();
    assert_eq!(
        says(&notes),
        [
            said("before"),
            shout("botHasTag"),
            shout("botGetBotTags"),
            said("after 0 0"),
        ]
    );
    assert!(
        notes
            .iter()
            .all(|note| matches!(note, RegionNote::Says(_) | RegionNote::Ran(_))),
        "the start left a note other than says and its ran events: {notes:?}"
    );
    // The ran events are the state entry alone, run to completion (the flag
    // this row's ran shape carries beside each event): the two `bot*` calls
    // sit inside it, neither stops the script, and the fixture carries no
    // other handler.
    assert_eq!(
        notes
            .iter()
            .filter_map(|note| match note {
                RegionNote::Ran(events) => Some(events.clone()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![vec![(RanEvent::StateEntry, true)]],
        "the start's ran events are not the state entry alone: {notes:?}"
    );
    worker.stop().unwrap();
}

/// A `bot*` call is not OSSL: with the gate's master switch off it still
/// answers the placeholder, while the next `os*` call stops the script with the
/// gate's text. The stop after the bot call is what proves the gate was
/// installed, so the bot call's survival is not a gate that never ran.
///
/// The `os*` half of the pair is `osMatchString`, which Q347 bound, so with the
/// switch on it answers its own body rather than the placeholder and says the
/// length of the list it returns instead of the placeholder's shout — the same
/// repair Q347 made to this pair in `ossl_routing.rs`. The two entries are the
/// group's value and its absolute index, one group of one match.
///
/// The `bot*` half is `botHasTag` for the reason the test above records: Q549
/// bound `botGetOwner`, the witness this pair was written against, and no
/// unbound `bot*` name answers a `key` any more.
#[test]
fn the_gate_does_not_stop_a_bot_call() {
    let source = b"default\n{\n    state_entry()\n    {\n\
        integer tagged = botHasTag(NULL_KEY, \"\");\n\
        llSay(0, \"bot \" + (string)tagged);\n\
        list l = osMatchString(\"a\", \"a\", 0);\n\
        llSay(0, \"os \" + (string)llGetListLength(l));\n\
    }\n}\n";
    let mut worker = ScriptThread::start().unwrap();
    worker
        .set_ossl_gate(gate("[OSSL]\nAllowOSFunctions = false\n"))
        .unwrap();
    let asset = Uuid::from_u128(0x5480_00aa);
    let (result, notes) = start(&worker, 0x5480_0002, asset, source, true);
    assert_eq!(result, Err(ScheduleError::Engine(DENIAL.to_owned())));
    assert_eq!(
        says(&notes),
        [
            shout("botHasTag"),
            said("bot 0"),
            HostSay {
                channel: DEBUG_CHANNEL,
                message: format!(
                    "Script error: Script {asset} encountered a problem and was stopped: {DENIAL}"
                )
                .into_bytes(),
            },
        ]
    );
    assert!(
        matches!(
            notes.last(),
            Some(RegionNote::Killed { message }) if message == DENIAL
        ),
        "the last note is not the gate's stop: {notes:?}"
    );

    // The switch back on: the same thread's next start answers again.
    worker
        .set_ossl_gate(gate("[OSSL]\nAllowOSFunctions = true\n"))
        .unwrap();
    let (result, notes) = start(&worker, 0x5480_0003, asset, source, true);
    result.unwrap();
    assert_eq!(
        says(&notes),
        [shout("botHasTag"), said("bot 0"), said("os 2"),]
    );
    worker.stop().unwrap();
}
