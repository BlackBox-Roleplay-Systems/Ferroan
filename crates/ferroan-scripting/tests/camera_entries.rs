// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480's four camera bindings at the entries that are not the region start:
//! the default-script run, the one-shot quanta run and the scheduled open.
//! The self-review's check-7 finding named this gap — the replay
//! (`crates/ferroan-scene/src/frame/tests/camera_replay.rs`) and its probe
//! carry the region start, and nothing here pinned the other environments,
//! so a name nil or refused in one of them would have passed the row. The
//! shape is Q492's (`tests/prim_url.rs`) for the pure pair and Q510's
//! (`tests/time_no_host.rs`) for the scene pair.
//!
//! The two installs the finding's environments rest on, both measured in
//! this tree: `register_scene` runs in `populate_say`, `populate_start` and
//! `populate_print` alone (the Q510 file's citation of `executor.cpp`), so
//! all four names exist in the default, quanta and scheduled environments —
//! while `drive_context`, the only place a scene host is installed
//! (`thread.rs`'s held drive, region start and rez entries), is not on the
//! `Command::ScriptSays`, `Command::Quanta` or `Command::Begin` routes. A
//! scene call from those entries therefore reaches `ferroan_scene_call`
//! with the thread-local empty and is refused at `executor.rs`'s Q432c
//! no-host check with the text below, instead of answering a constant from
//! nowhere — the row's two getters resolve and refuse here, and answer the
//! pin's `1.7778f`/`1.0472f` only where a region host is installed, which
//! the replay holds. The two deprecated calls are pure (Q432b's lane): they
//! resolve in every environment that installs the generated `register_pure`
//! and their `Outcome::Shout` speaks through the environment's own `ll.Say`
//! — which `populate_say` carries and `populate_print` does not, so the
//! quanta and scheduled runs see the calls live and the shouts drop, exactly
//! as Q492's six measured for the prim URL row.
//!
//! The eval entry is not pinned here and the exclusion is reasoned, not
//! measured: `ferroan_executor_open` populates with `populate_memory` alone,
//! no binding of this row is registered in it, and none of the four names is
//! an engine native (`lll.cpp`), so an eval chunk calling one reads nil and
//! dies there as it would for any unbound name — the behaviour the Q510
//! file's eval half exists for is the engine-native case, and Q492's row
//! left eval unpinned for the same class. The region start's own coverage
//! stays in the replay; the pin's four bodies are cited there and in the
//! binding files.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::{DEBUG_CHANNEL, ScriptThread};

/// Q432c's refusal of a scene call with no host installed — the text the
/// `time_no_host.rs` file pins for the Time row's two bindings at the same
/// entries, and the text this row's two getters carry here.
const NO_HOST: &str = "scene call without a host: the script is not a region script";

/// The pin's two deprecated texts, the pair `HalcyonChecksTests.cs` 212-213
/// names and the replay holds on DEBUG_CHANNEL (`SlConst.cs` 77).
const TAKE_SHOUT: &str = "Script error: Command deprecated: llTakeCamera";
const RELEASE_SHOUT: &str = "Script error: Command deprecated: llReleaseCamera";

/// The default-script run over the recording's own source: the say pair
/// installs (`populate_say`), so the two deprecated calls shout into the
/// run's say list beside the script's four channel-0 says — six lines in the
/// recording's own order — and the run then dies at the recording's first
/// bare getter. The fault this route carries is the refusal's own text,
/// measured here: the `ScriptSays` path hands the run's fault the full
/// `scene call without a host` message, where the quanta route's bare call
/// keeps the engine's short stop string (the Q510 file's measurement of
/// `Command::Quanta`, `executor.cpp` 4472-4478) — two routes, two
/// propagations of the same refusal, each pinned by its own file. A name nil
/// in this environment faults the first call that uses it, so the six says
/// fail instead of the run silently shouting nothing; a getter that ANSWERED
/// a constant here would run to the end and fail the fault assert.
#[test]
fn the_default_run_shouts_the_pair_and_refuses_the_first_getter() {
    let source = include_str!("../../../fixtures/script-oracle/camera.lsl");
    let mut worker = ScriptThread::start().unwrap();
    let run = worker.run_script_says(source.as_bytes(), true).unwrap();
    let want = [
        (0i32, "before take".to_owned()),
        (DEBUG_CHANNEL, TAKE_SHOUT.to_owned()),
        (0, "after take".to_owned()),
        (0, "before release".to_owned()),
        (DEBUG_CHANNEL, RELEASE_SHOUT.to_owned()),
        (0, "after release".to_owned()),
    ];
    assert_eq!(
        run.says.len(),
        want.len(),
        "the default run said {} lines, the environment carries six: {:?}",
        run.says.len(),
        run.says
    );
    for (got, (channel, text)) in run.says.iter().zip(want) {
        assert_eq!(
            got.channel, channel,
            "the default run said on channel {}, the environment's pair says {}",
            got.channel, channel
        );
        assert_eq!(
            got.message,
            text.as_bytes(),
            "the default run's say is not the pin's text"
        );
    }
    assert_eq!(
        run.fault.as_deref(),
        Some(NO_HOST),
        "the default run's fault is not the refusal's own text, measured this round"
    );
    worker.stop().unwrap();
}

/// The quanta (scheduled) environment resolves all four names on both of its
/// entries: the one-shot `run_quanta` and the kept `begin_script`/
/// `resume_script` session, both filled from the one `populate_print`
/// install whose generated `register_pure` and `register_scene` are the
/// default run's and the region start's. The source is the recording's calls
/// in their Luau form — these entries compile Luau and refuse an LSL asset —
/// with a `print` after each pure call (the shouts drop where no `ll.Say` is
/// installed, Q492's measurement) and the two getters pcall'd so the
/// no-host refusal lands in the script's own hands with the text comparable,
/// the Q510 shape. `lived` at the end proves the refusals did not stop the
/// script; a name nil in this environment faults the call that uses it, so
/// the lines fail instead of the run silently answering nothing.
#[test]
fn the_quanta_and_scheduled_runs_see_the_four() {
    let source = br#"ll.TakeCamera("01234567-89ab-cdef-0123-456789abcdef")
print("after take")
ll.ReleaseCamera("fedcba98-7654-3210-fedc-ba9876543210")
print("after release")
local ok, err = pcall(ll.GetCameraAspect)
print("aspect=" .. tostring(ok) .. "|" .. tostring(err))
local ok2, err2 = pcall(ll.GetCameraFOV)
print("fov=" .. tostring(ok2) .. "|" .. tostring(err2))
print("lived")
"#;
    let want =
        format!("after take\nafter release\naspect=false|{NO_HOST}\nfov=false|{NO_HOST}\nlived");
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
