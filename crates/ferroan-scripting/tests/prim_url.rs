// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q492's prim URL and particle burst recording (P4.G10.6).
//!
//! The recording is `fixtures/script-oracle/primurl.txt`, written by
//! `tools/script-oracle` from a real Phlox engine at the pin: one script
//! calling each of the row's six functions, every chat line the run produced
//! — the twelve channel-0 says (the six before/after pairs), the four
//! `Command deprecated` shouts on DEBUG_CHANNEL (`LSLSystemAPI.cs`
//! 10123-10126 through `Deprecated` 279 and `ShoutError` 658-662), each
//! immediately before the say that follows its own call, and
//! `llRefreshPrimURL`'s `llRefreshPrimURL - not yet supported` shout
//! (17499, the text `StringListRowTests.cs` 217-220 names) in the same
//! place. `llSetPrimURL` is the pin's empty body (17497): the say after it
//! arrives with no line of its own. `primurl.sha256` is that file's SHA-256,
//! the per-set digest the oracle tool writes beside every recording (Q432).
//!
//! The two `particles` lines hold the harness part's `ParticleSystem` byte
//! count (`SceneObjectPart.cs` 826) around the run: the four bursts are the
//! deprecated no-ops above and write no particle system, so the count stays at
//! the part's initial empty bytes (`SceneObjectPart.cs` 391) — the row's "the
//! particle system the bursts write" clause is this: none. Ferroan's match is
//! structural and this test states it: the six bindings are pure (Q432b's
//! lane, `bindings_gen.rs` 13-17), so none crosses to the frame and no script
//! call writes a particle system here. The part's `particles` field
//! (`crates/ferroan-scene/src/objects.rs` 216) is filled only from storage —
//! the `ParticleSystem` column of SQLite, MySQL and PostgreSQL (981, 1870 and
//! 2613) and an XML2 or OAR import (`xml_read.rs` 383) — and it is what the
//! object update already sends (`prim_update.rs` 510's `PSBlock`,
//! `compressed_update.rs` 230 and 274), so the wire path the row's live clause
//! names exists on Ferroan's side and stays at the loaded part's value because
//! neither server writes one from these calls. This row touches none of those
//! paths. The replay runs the region start, which carries no part, so the
//! particle observation has no Ferroan side to read here; the binding files
//! cite the same pin lines.
//!
//! The replay runs the same source through the region start — the production
//! path for a loaded prim's scripts — and compares every line. A run that
//! faulted or was killed would hand a `Fault` or `Killed` note instead of the
//! says, so the comparison also proves no deprecated call stopped the script
//! and `llSetPrimURL` threw nothing.
//!
//! The two tests beside the replay cover the rest of the environments that
//! install the six names, the coverage `game_control.rs` carries beside its
//! replay for Q481's seven. The default-script run takes the same source
//! through `run_script_says`, the entry whose record keeps every say instead
//! of the first, and compares all seventeen recorded lines: this environment
//! installs the say pair (`populate_say`'s `register_say`), and the pure
//! lane's `Outcome::Shout` speaks through the environment's own `ll.Say`
//! (`say_on_debug_channel`), so the five DEBUG_CHANNEL shouts ride into the
//! say list beside the script's twelve and the whole recording is compared
//! in order. The quanta (scheduled) entries compile Luau and refuse an LSL
//! asset, so that run takes the six calls in their Luau form with a `print`
//! after each: the say functions stay out of that environment
//! (`populate_print`), the shouts drop where no `ll.Say` is installed, and a
//! name nil in either environment faults the first call that uses it, so the
//! seventeen says or the six prints fail instead of the run silently
//! shouting nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, HostSay, RanEvent, RegionNote, RegionSink,
    ScriptThread, StartRouting,
};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The window that proves nothing more arrived.
const SETTLE: Duration = Duration::from_millis(500);

/// One recording: the lines `primurl.txt` holds.
#[derive(Default)]
struct Recording {
    script: Option<String>,
    asset: Option<String>,
    particles_before: Option<i64>,
    particles_after: Option<i64>,
    says: Vec<HostSay>,
    run_state: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "a half byte in the recording");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// `primurl.txt`, after checking its digest, the pin and the engine.
fn recording() -> Recording {
    let text = include_str!("../../../fixtures/script-oracle/primurl.txt");
    let digest = include_str!("../../../fixtures/script-oracle/primurl.sha256");
    assert_eq!(
        digest.trim(),
        sha256_hex(text.as_bytes()),
        "primurl.sha256 is not the digest of primurl.txt"
    );
    let mut recording = Recording::default();
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a primurl.txt line has no value: {line}"));
        match key {
            "pin" => assert_eq!(rest, PIN, "primurl.txt is not the recording at the pin"),
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "primurl.txt is not Phlox's recording"
                )
            }
            "script" => recording.script = Some(rest.to_owned()),
            "asset" => recording.asset = Some(rest.to_owned()),
            "particles" => {
                let (when, count) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a particles line has no count: {line}"));
                let count: i64 = count
                    .parse()
                    .unwrap_or_else(|error| panic!("a particles count is not a number: {error}"));
                match when {
                    "before" => recording.particles_before = Some(count),
                    "after" => recording.particles_after = Some(count),
                    other => panic!("unknown particles line in primurl.txt: {other}"),
                }
            }
            "said" => {
                let (channel, bytes) = rest.split_once(' ').expect("a said line has two words");
                recording.says.push(HostSay {
                    channel: channel.parse().unwrap(),
                    message: hex_decode(bytes),
                });
            }
            "run-state" => recording.run_state = Some(rest.to_owned()),
            other => panic!("unknown line in primurl.txt: {other}"),
        }
    }
    assert!(recording.script.is_some() && recording.asset.is_some());
    assert!(recording.particles_before.is_some() && recording.particles_after.is_some());
    assert!(recording.run_state.is_some());
    recording
}

/// The routing a region-start test hands the script thread, as the
/// script thread's own tests do: no stored choice, on a region with the
/// shipped ini's layout (Phlox the default, both engines loaded, no saved
/// state). Q492's source carries no `//YEngine:` header, so the routing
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

/// The ran events the notes carry, in order. The trace (P4.6) rides the sink
/// beside the says; the region's delivery ignores it.
fn ran_events(notes: &[RegionNote]) -> Vec<(RanEvent, bool)> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Ran(events) => events.clone(),
            _ => Vec::new(),
        })
        .collect()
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

/// The whole run against the pin: every say in order — the six before/after
/// pairs on channel 0, the four deprecated-burst shouts on DEBUG_CHANNEL each
/// immediately before the say that follows its own call, `llSetPrimURL`
/// silent, and `llRefreshPrimURL`'s shout in the same place — with the start
/// finishing, the one event the script holds running to completion and nothing
/// else in the trace, and no fault or kill note. The five shouts carry the
/// pin's text, so a binding that shouted nothing, a different text, or stopped
/// the script where the pin goes on, fails here.
#[test]
fn the_prim_url_run_matches_the_phlox_recording() {
    let recording = recording();
    let source = include_str!("../../../fixtures/script-oracle/primurl.lsl");
    assert_eq!(
        recording.script.as_deref(),
        Some(sha256_hex(source.as_bytes()).as_str()),
        "the recording is not of primurl.lsl"
    );
    assert_eq!(
        recording.run_state.as_deref(),
        Some("Waiting"),
        "the pin's script did not finish waiting"
    );
    let asset = Uuid::parse_str(recording.asset.as_deref().expect("an asset line")).unwrap();

    let mut worker = ScriptThread::start().unwrap();
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let result = worker
        .region_start(
            Uuid::from_u128(0x4920_0001),
            asset,
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            // No URL module: the prim URL and particle burst row's script
            // never calls the four `ll*` URL calls (P4.F3.9, Q373).
            None,
        )
        .map(|_| ());
    assert!(
        result.is_ok(),
        "the region start did not finish: {result:?}"
    );
    let notes = notes(&rx);
    // The ran-event trace rides the sink beside the says, as the Timers work
    // (P4.6) put it there, and the region's delivery ignores it: this row
    // carries the says, so the trace is tolerated and `game_control.rs`'s
    // replay tolerates it the same way. A fault or a kill note is not — the
    // pin's script reached `Waiting` with every say below.
    assert!(
        notes
            .iter()
            .all(|note| matches!(note, RegionNote::Says(_) | RegionNote::Ran(_))),
        "the start left a note other than says or the trace: {notes:?}"
    );
    // The trace is the recording's own and not the implementation's: the
    // source whose SHA-256 the recording pins holds one state with one
    // `state_entry` handler and no `changed`, no timer and no listen, so the
    // only event a start can complete is that one. A timer wake, or an event
    // the state has no handler for, fails here.
    assert_eq!(
        ran_events(&notes),
        [(RanEvent::StateEntry, true)],
        "the start's trace is not the script's one event"
    );
    assert_eq!(says(&notes), recording.says, "the says are not the pin's");

    // The five shouts are on DEBUG_CHANNEL, the channel the pin routes a
    // script error on (SlConst.cs 77); the row names all five calls, so none
    // may be missing nor moved to channel 0, and each burst's text is its
    // own — a swapped or merged shout fails the say compare above and is
    // named here.
    let shouts: Vec<&HostSay> = recording
        .says
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .collect();
    assert_eq!(
        shouts.len(),
        5,
        "the recording holds five shouts, not {}",
        shouts.len()
    );
    let want = [
        "Script error: Command deprecated: llMakeExplosion",
        "Script error: Command deprecated: llMakeFountain",
        "Script error: Command deprecated: llMakeSmoke",
        "Script error: Command deprecated: llMakeFire",
        "Script error: llRefreshPrimURL - not yet supported",
    ];
    for (shout, text) in shouts.iter().zip(want) {
        let got = String::from_utf8(shout.message.clone()).expect("the shout is ASCII");
        assert_eq!(got, text, "a shout is not the pin's text");
    }

    // The recording's particle lines: the pin's part particle system before
    // and after the run. The run wrote nothing — the four bursts are the
    // deprecated no-ops above — and the count is the part's initial empty
    // bytes (SceneObjectPart.cs 391, 826). Ferroan's match is structural:
    // the six bindings are pure and never cross to the frame, so no script
    // call writes a particle system here (the module doc above carries the
    // reasoning and the field's own writers, and the binding files cite the
    // same pin lines).
    assert_eq!(
        recording.particles_before, recording.particles_after,
        "the recording's particle system changed across the run"
    );
    assert_eq!(
        recording.particles_before,
        Some(0),
        "the pin's part particle system is not the initial empty bytes"
    );
    worker.stop().unwrap();
}

/// The default-script run resolves the six names too, and says what the
/// recording says there: the same source through `run_script_says`, the
/// entry whose record keeps every `ll.Say` line instead of the first,
/// against all seventeen recorded lines. The environment installs the say
/// pair, and the pure lane's `Outcome::Shout` speaks through the
/// environment's own `ll.Say` (`say_on_debug_channel`), so the five
/// DEBUG_CHANNEL shouts ride into the say list beside the script's twelve
/// and the whole recording is compared in order — a call that shouted
/// nothing, in another order, or on another channel fails the compare. A
/// name nil in this environment faults the first call that uses it — the run
/// keeps the says made before the fault and hands the fault text
/// (`HostScriptRun`), so the list stops at the call and the `None` assert
/// below fails. The registration this exercises is `populate_say`'s generated
/// `register_pure`, the one the region start's and the quanta entries reach.
#[test]
fn the_default_run_says_the_seventeen_lines() {
    let recording = recording();
    let source = include_str!("../../../fixtures/script-oracle/primurl.lsl");
    assert_eq!(
        recording.script.as_deref(),
        Some(sha256_hex(source.as_bytes()).as_str()),
        "the recording is not of primurl.lsl"
    );
    let mut worker = ScriptThread::start().unwrap();
    let run = worker.run_script_says(source.as_bytes(), true).unwrap();
    assert!(
        run.fault.is_none(),
        "the default run faulted before the script finished: {:?}",
        run.fault
    );
    assert_eq!(
        recording.says.len(),
        17,
        "the recording holds seventeen said lines, not {}",
        recording.says.len()
    );
    assert_eq!(
        run.says, recording.says,
        "the default run's says are not the recording's"
    );
    worker.stop().unwrap();
}

/// The quanta (scheduled) environment resolves the six names on both of its
/// entries: the one-shot `run_quanta` and the kept session
/// `begin_script`/`resume_script` builds, both filled from the one
/// `populate_print` install whose generated `register_pure` is the region
/// start's and the default run's — the Q342 review's fault family, the names
/// nil in the scheduled environment while `populate_say` carried them. The
/// source is `primurl.lsl`'s six calls in their Luau form, the arguments the
/// recorded source passes: these entries compile Luau and refuse an LSL
/// asset (`ferroan_executor_run_quanta`'s header check), and the bodies read
/// none of the arguments, as the pin's do. The `print` after each call is the
/// observable because the say functions stay out of this environment
/// (`populate_print` keeps them out — a quanta script has no chat to shout
/// into), so `say_on_debug_channel` finds no `ll.Say` and the shouts drop,
/// and a name nil in this environment faults the call that uses it, so the
/// six lines fail instead of the script silently shouting nothing. This is
/// the shape `game_control.rs`'s quanta test and thread.rs's
/// scheduled-binding tests carry for the same gap.
#[test]
fn the_quanta_and_scheduled_runs_see_the_six() {
    let source = br#"ll.MakeExplosion(1, 1.0, 1.0, 1.0, 1.0, "t", vector(1.0, 2.0, 3.0))
print("after explosion")
ll.MakeFountain(1, 1.0, 1.0, 1.0, 1.0, 0, "t", vector(1.0, 2.0, 3.0), 0.5)
print("after fountain")
ll.MakeSmoke(1, 1.0, 1.0, 1.0, 1.0, "t", vector(1.0, 2.0, 3.0))
print("after smoke")
ll.MakeFire(1, 1.0, 1.0, 1.0, 1.0, "t", vector(1.0, 2.0, 3.0))
print("after fire")
ll.SetPrimURL("http://example.invalid/")
print("after primurl")
ll.RefreshPrimURL()
print("after refreshprimurl")
"#;
    let want = "after explosion\nafter fountain\nafter smoke\nafter fire\nafter primurl\nafter refreshprimurl";
    let mut worker = ScriptThread::start().unwrap();
    let run = worker.run_quanta(source, 0.001, 1.0).unwrap();
    assert_eq!(
        run.first_status, 0,
        "the one-shot quanta run did not finish: {}",
        run.printed
    );
    assert_eq!(run.printed, want, "the one-shot quanta run's prints");
    let mut slice = worker.begin_script(1, source, 0.001, 1.0).unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 16 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the kept scheduled session did not finish: {}",
        slice.printed
    );
    assert_eq!(slice.printed, want, "the kept scheduled session's prints");
    worker.stop().unwrap();
}
