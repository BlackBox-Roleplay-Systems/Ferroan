// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q482d (P4.G9.8d) the `ll` teleport throttle: the recording's three sections
//! replayed on a clock this file supplies, and the readout the refusals leave.
//!
//! `fixtures/script-oracle/teleport-throttle.txt` is the SchedulerHarness
//! recording at Pin10. A real Phlox engine ran the three scripts in
//! `fixtures/script-oracle/teleport-throttle-*.lsl` on the **wall clock**, and
//! that is the one thing this set does differently from `sleeps` and `teleports`:
//! the pin's bucket reads `Environment.TickCount64` inside its lock
//! (`LSLSystemAPI.cs` 4392), not `InWorldz.Phlox.Util.Clock.Now`, and `Clock`'s
//! own default source is that same reading, so freezing the engine clock would
//! have stopped the `llSleep` the legs are paced by and left the bucket running
//! behind it. The legs are paced by real sleeps instead, which is why the
//! recording's `leg` lines name each one's length.
//!
//! This file replays the same call sequences through [`TeleportThrottle::allows`]
//! on a clock it supplies: each leg's reading is the running total of the sleeps
//! the script text carries, and the calls inside a leg share one reading, which
//! is what back-to-back calls on a real engine amount to against a 1,400 ms
//! refill period. Every decision it reaches has to match the recording — the
//! `tp` lines for the calls the bucket answered, down to the position and the
//! look the script's own statement carries, and the debug-channel `said` lines
//! for the calls it refused, in the order the script made them.
//!
//! The two halves are each other's witness and neither is enough alone. The
//! recording is what the engine at the pin did; this file is what the bucket
//! Ferroan ships does about it. A bucket that answered a fifth call in the burst
//! would pass the recording's counts and fail the order, and an engine that had
//! refused a call the bucket would have answered would fail here too.
//!
//! One test in this binary and not several, as `xml_depth_readout.rs` in
//! `ferroan-http` does: `ferroan_diag`'s counters are process global, so the
//! readout at the end has to run in the same sequence as the replay that fills
//! it, and two tests here would see each other's refusals.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_diag::{SCRIPT_TELEPORT_THROTTLE_LOCKOUT, TRANQUILLITY_PIN};
use ferroan_scripting::{DEBUG_CHANNEL, SL_TELEPORT_LOCKOUT_MS, TeleportCall, TeleportThrottle};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/teleport-throttle.txt");
const DIGEST: &str = include_str!("../../../fixtures/script-oracle/teleport-throttle.sha256");

/// The three sections' scripts, as the recording's own `script` lines name them.
const THROTTLE_LSL: &str =
    include_str!("../../../fixtures/script-oracle/teleport-throttle-throttle.lsl");
const LANDMARK_LSL: &str =
    include_str!("../../../fixtures/script-oracle/teleport-throttle-landmark-missing.lsl");
const SHARED_LSL: &str =
    include_str!("../../../fixtures/script-oracle/teleport-throttle-shared.lsl");

/// One `tp` line: the agent the scene was asked about, the handle it asked for
/// and the two vectors the body passed. Its ninth word, the flags, belongs to
/// the teleport path and not to the throttle; the teleports replay compares it.
struct TtTeleport {
    agent: Uuid,
    handle: u64,
    position: [f32; 3],
    look_at: [f32; 3],
}

/// One `said` line: the channel and the text it carried.
struct TtSaid {
    channel: i32,
    message: String,
}

/// One leg of a section's script: the sleep it waits out and the calls it makes.
struct TtLeg {
    sleep_ms: u64,
    calls: Vec<TtPlanned>,
}

/// One call the script text makes, and what the pin does with it.
struct TtPlanned {
    /// Which of the two the call is: one the bucket sees, and one the pin turns
    /// away before it reaches.
    kind: TtPlannedKind,
    /// The position and look the statement carries, in the order the pin hands
    /// them to the transfer module.
    position: [f32; 3],
    look_at: [f32; 3],
}

enum TtPlannedKind {
    /// The bucket sees the call, and this is which of its three functions the
    /// pin reaches the throttle from.
    Bucket(TeleportCall),
    /// The pin turns the call away before the bucket: `LSLSystemAPI.cs` 4612-4631
    /// searches the prim's inventory for the landmark, finds nothing, shouts at
    /// 4630 and returns at 4631, ahead of the throttle at 4633. The string is
    /// the landmark name the shout would carry. The harness gives the prim no
    /// landmark, so every non-empty argument the set writes is that case.
    BeforeBucket(String),
}

/// One section of the recording.
struct TtSection {
    name: String,
    engine: String,
    legs: Vec<TtLeg>,
    region_name: String,
    region_handle: u64,
    world_loc: (u32, u32),
    size: (u32, u32),
    scope: Uuid,
    part_owner: Uuid,
    grant_mask: u32,
    avatar: Option<Uuid>,
    tps: Vec<TtTeleport>,
    says: Vec<TtSaid>,
    chat_count: usize,
    /// The texts the region's chat path delivered to the owner's client.
    delivered: Vec<String>,
    delivered_count: usize,
    /// The texts that reached the owner's inbox, where the recording holds any.
    inbox: Vec<String>,
    inbox_count: usize,
    run_state: String,
}

impl TtSection {
    /// The debug-channel lines, in the order the engine said them.
    fn shouts(&self) -> Vec<&str> {
        self.says
            .iter()
            .filter(|say| say.channel == DEBUG_CHANNEL)
            .map(|say| say.message.as_str())
            .collect()
    }

    /// The script text the recording's `script` line for this section names.
    fn script(&self) -> &'static str {
        match self.name.as_str() {
            "throttle" => THROTTLE_LSL,
            "landmark-missing" => LANDMARK_LSL,
            "shared" => SHARED_LSL,
            other => panic!(
                "the recording carries a {} section this file does not",
                other
            ),
        }
    }
}

/// What one call came to, as this file's replay reached it.
enum TtOutcome {
    /// The bucket answered it: a `tp` line, with the two vectors it carried.
    Teleport([f32; 3], [f32; 3]),
    /// The bucket refused it: its own shout, which is a `said` line.
    Throttled(&'static str),
    /// The pin turned it away before the bucket: the landmark's own shout.
    Landmark(String),
}

/// The recording, checked against its own digest and its own script lines.
fn tt_recording() -> Vec<TtSection> {
    assert_eq!(
        tt_sha256(RECORDING.as_bytes()),
        DIGEST.trim(),
        "the digest does not cover the recording"
    );

    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut sections: Vec<TtSection> = Vec::new();
    let mut pin: Option<&str> = None;
    let mut engine: Option<&str> = None;
    for line in RECORDING.lines() {
        let mut words = line.split_whitespace();
        let key = words
            .next()
            .unwrap_or_else(|| panic!("an empty line in teleport-throttle.txt"));
        let rest: Vec<&str> = words.collect();
        match key {
            "pin" => {
                assert!(sections.is_empty(), "a pin line comes after a section");
                assert_eq!(rest.len(), 1, "a pin line names one revision");
                pin = Some(rest[0]);
            }
            "engine" if sections.is_empty() && scripts.is_empty() => {
                engine = Some(rest[0]);
            }
            "script" => {
                assert!(
                    sections.is_empty(),
                    "a script line comes after a section: the three are the header's"
                );
                assert_eq!(rest.len(), 2, "a script line names a file and a hash");
                scripts.push((rest[0].to_owned(), rest[1].to_owned()));
            }
            "section" => {
                assert_eq!(rest.len(), 1, "a section line names one slug");
                let name = rest[0];
                // The name alone has to be one this file knows: an unknown slug
                // would leave `script()` to find it out later, after the leg lines
                // below had already been collected into a section.
                assert!(
                    matches!(name, "throttle" | "landmark-missing" | "shared"),
                    "the recording carries a {name} section this file does not"
                );
                sections.push(TtSection {
                    name: name.to_owned(),
                    engine: String::new(),
                    // Empty here and filled by the section's own `leg` lines: the
                    // plan the script text carries is read beside them, and the two
                    // have to agree on every leg's sleep.
                    legs: Vec::new(),
                    region_name: String::new(),
                    region_handle: 0,
                    world_loc: (0, 0),
                    size: (0, 0),
                    scope: Uuid::nil(),
                    part_owner: Uuid::nil(),
                    grant_mask: 0,
                    avatar: None,
                    tps: Vec::new(),
                    says: Vec::new(),
                    chat_count: 0,
                    delivered: Vec::new(),
                    delivered_count: 0,
                    inbox: Vec::new(),
                    inbox_count: 0,
                    run_state: String::new(),
                });
            }
            _ => {
                let section = sections
                    .last_mut()
                    .unwrap_or_else(|| panic!("a {key} line comes before any section"));
                tt_line(section, key, &rest, line);
            }
        }
    }

    assert_eq!(
        pin,
        Some(TRANQUILLITY_PIN),
        "the recording names another pin"
    );
    assert_eq!(
        engine,
        Some("InWorldz.Phlox"),
        "the recording is not of the Phlox engine"
    );
    assert_eq!(
        scripts.len(),
        sections.len(),
        "the recording names {} scripts and carries {} sections",
        scripts.len(),
        sections.len()
    );
    for ((file, hash), section) in scripts.iter().zip(&sections) {
        assert_eq!(
            file,
            &format!("teleport-throttle-{}.lsl", section.name),
            "the recording's script {} is not its {} section's",
            file,
            section.name
        );
        assert_eq!(
            tt_sha256(section.script().as_bytes()),
            *hash,
            "the {} section's script is not the one the recording digests",
            section.name
        );
    }
    sections
}

/// One non-header line of a section, into the field its key names.
fn tt_line(section: &mut TtSection, key: &str, rest: &[&str], line: &str) {
    match key {
        "engine" => {
            assert_eq!(rest.len(), 1, "an engine line names one engine");
            section.engine = rest[0].to_owned();
        }
        "leg" => {
            assert_eq!(rest.len(), 2, "a leg line names a leg and a sleep");
            section.legs.push(TtLeg {
                sleep_ms: tt_u64(rest[1], line),
                calls: Vec::new(),
            });
        }
        "region" => {
            // The name is the pin's own and carries spaces ("Unit test region"),
            // so it is everything ahead of the six figures the line ends in, as
            // the teleports replay reads the same line.
            assert!(
                rest.len() >= 7,
                "a region line carries a name and six fields: {line}"
            );
            let split = rest.len() - 6;
            section.region_name = rest[..split].join(" ");
            section.region_handle = tt_u64(rest[split], line);
            section.world_loc = (tt_u32(rest[split + 1], line), tt_u32(rest[split + 2], line));
            section.size = (tt_u32(rest[split + 3], line), tt_u32(rest[split + 4], line));
            section.scope = tt_uuid(rest[split + 5], line);
        }
        "part" => {
            assert_eq!(rest.len(), 5, "a part line carries five fields");
            section.part_owner = tt_uuid(rest[0], line);
        }
        "grant" => {
            assert_eq!(rest.len(), 2, "a grant line carries a granter and a mask");
            assert_eq!(
                tt_uuid(rest[0], line),
                section.part_owner,
                "the {} section's grant is not its part's owner",
                section.name
            );
            section.grant_mask = tt_u32(rest[1], line);
        }
        "avatar" => {
            assert!(
                rest.len() == 2 || rest.len() == 4,
                "an avatar line carries an id and a position or none: {line}"
            );
            section.avatar = Some(tt_uuid(rest[0], line));
            assert_eq!(
                section.avatar,
                Some(section.part_owner),
                "the {} section's avatar is not its part's owner",
                section.name
            );
        }
        "tp" => {
            assert_eq!(rest.len(), 9, "a tp line carries nine fields");
            section.tps.push(TtTeleport {
                agent: tt_uuid(rest[0], line),
                handle: tt_u64(rest[1], line),
                position: tt_vec3(&rest[2..5], line),
                look_at: tt_vec3(&rest[5..8], line),
            });
        }
        "chat" => section.chat_count = tt_usize(rest[0], line),
        "said" => {
            assert_eq!(rest.len(), 2, "a said line carries a channel and a hash");
            section.says.push(TtSaid {
                channel: tt_i32(rest[0], line),
                message: tt_text(rest[1], line),
            });
        }
        "delivered" => section.delivered_count = tt_usize(rest[0], line),
        "chat-to-avatar" => {
            assert_eq!(rest.len(), 3, "a chat-to-avatar line carries three fields");
            section.delivered.push(tt_text(rest[2], line));
        }
        "inbox" => section.inbox_count = tt_usize(rest[0], line),
        "im" => {
            assert_eq!(rest.len(), 2, "an im line carries a sender and a hash");
            section.inbox.push(tt_text(rest[1], line));
        }
        "run-state" => section.run_state = rest.join(" "),
        other => panic!("unknown line in teleport-throttle.txt: {other}"),
    }
}

/// One section's script text read into legs: an `llSleep` line opens the leg
/// that waits it out, and every call after it belongs to that leg until the
/// next sleep. A line this reader does not know is a failure and not a skip, so
/// a script that grew a statement the replay cannot honour stops here rather
/// than replaying less than it says.
fn tt_plan(script: &str, section: &str) -> Vec<TtLeg> {
    let mut legs = vec![TtLeg {
        sleep_ms: 0,
        calls: Vec::new(),
    }];
    let mut in_body = false;
    let mut closed = 0;
    for raw in script.lines() {
        let line = raw.trim();
        if line.is_empty() || line == "default {" {
            continue;
        }
        if line == "}" {
            // The script is `default {` over `state_entry() {`, so the first
            // closing brace ends the body and the second ends `default`. Reading
            // the brace here rather than skipping it is what lets the body's own
            // brace close it: skipped above, it left `in_body` true for every
            // script the tool writes and the check below fired on all three.
            if in_body {
                in_body = false;
            }
            closed += 1;
            continue;
        }
        if line.ends_with("state_entry() {") {
            in_body = true;
            continue;
        }
        assert!(
            in_body,
            "a {section} script line outside state_entry: {line}"
        );
        if let Some(rest) = line.strip_prefix("llSleep(") {
            let secs = rest
                .strip_suffix(");")
                .unwrap_or_else(|| panic!("an llSleep that does not end in `);`: {line}"));
            // Rounded, not truncated: the harness writes one decimal place and
            // requires a whole hundred milliseconds, and a one-decimal reading
            // times 1000.0 lands a hair under the integer often enough to
            // matter — 32.3 s is 32299.999999999996, and three more leg lengths
            // inside the harness's two-minute settle cap are the same. No leg
            // this set carries is one of them, so the rounding changes no
            // reading here; it is what keeps a leg added later from disagreeing
            // with the recording's own `leg` line, which the comparison below
            // holds it against.
            let ms = (secs
                .parse::<f64>()
                .unwrap_or_else(|error| panic!("{line}: {error}"))
                * 1000.0)
                .round() as u64;
            legs.push(TtLeg {
                sleep_ms: ms,
                calls: Vec::new(),
            });
        } else if line == "llSay(0, \"done\");" {
            // The script's one line, and the recording's `done` guard.
        } else {
            let leg = legs
                .last_mut()
                .unwrap_or_else(|| panic!("the {section} script has no leg to put a call in"));
            leg.calls.push(tt_call(line, section));
        }
    }
    assert!(!in_body, "the {section} script's state_entry never closed");
    assert_eq!(
        closed, 2,
        "the {section} script is `default` over `state_entry` and so carries two closing braces, and it carries {closed}"
    );
    legs
}

/// One call statement, classified by the argument the pin reads.
fn tt_call(line: &str, section: &str) -> TtPlanned {
    let open = line
        .find('(')
        .unwrap_or_else(|| panic!("a {section} call with no argument list: {line}"));
    let close = line
        .rfind(')')
        .unwrap_or_else(|| panic!("a {section} call with no closing bracket: {line}"));
    let name = &line[..open];
    let args = tt_args(&line[open + 1..close]);
    match name {
        "llTeleportAgent" => {
            assert_eq!(
                args.len(),
                4,
                "an llTeleportAgent carries four arguments: {line}"
            );
            let position = tt_vec3(&tt_args_words(&args[2]), line);
            let look_at = tt_vec3(&tt_args_words(&args[3]), line);
            let landmark = tt_string(&args[1], line);
            let kind = if landmark.is_empty() {
                TtPlannedKind::Bucket(TeleportCall::Agent)
            } else {
                TtPlannedKind::BeforeBucket(landmark)
            };
            TtPlanned {
                kind,
                position,
                look_at,
            }
        }
        "llTeleportAgentGlobalCoords" => {
            assert_eq!(
                args.len(),
                4,
                "an llTeleportAgentGlobalCoords carries four arguments: {line}"
            );
            TtPlanned {
                kind: TtPlannedKind::Bucket(TeleportCall::AgentGlobalCoords),
                // The global-coordinates form passes its second vector as the
                // region position (`LSLSystemAPI.cs` 4650-4651), which is the
                // third argument the script writes.
                position: tt_vec3(&tt_args_words(&args[2]), line),
                look_at: tt_vec3(&tt_args_words(&args[3]), line),
            }
        }
        other => panic!("a {section} script calls {other}, which the row does not name"),
    }
}

/// The recording's own decisions: one per call, in the order the script makes
/// them, on the clock the script's sleeps put it at. The legs are the plan read
/// out of the section's script text, whose sleeps the test has just held equal to
/// the `leg` lines the engine itself recorded.
fn tt_replay(planned: &[TtLeg]) -> Vec<TtOutcome> {
    // The bucket is built when the script finishes loading and its first reading
    // is that same reading, so the base is free and a leg's reading is the total
    // of the sleeps ahead of it.
    let mut bucket = TeleportThrottle::new(0);
    let mut reading = 0u64;
    let mut out = Vec::new();
    for leg in planned {
        reading += leg.sleep_ms;
        for call in &leg.calls {
            match &call.kind {
                TtPlannedKind::BeforeBucket(landmark) => {
                    out.push(TtOutcome::Landmark(landmark.clone()))
                }
                TtPlannedKind::Bucket(kind) => {
                    if bucket.allows(reading, *kind) {
                        out.push(TtOutcome::Teleport(call.position, call.look_at));
                    } else {
                        out.push(TtOutcome::Throttled(kind.shout()));
                    }
                }
            }
        }
    }
    out
}

/// The pin's own sentence for a landmark the inventory does not hold,
/// `LSLSystemAPI.cs` 4630 at Pin10, with the `Script error: ` prefix `ShoutError`
/// adds at 658-663 and the name the script asked for where the pin concatenates
/// one. This file states it and the recording witnesses that the engine said it.
fn tt_landmark_shout(landmark: &str) -> String {
    format!(
        "Script error: llTeleportAgent: Could not find landmark '{landmark}' in the object's inventory."
    )
}

#[test]
fn the_recording_replays_on_an_injected_clock() {
    let sections = tt_recording();
    assert_eq!(
        sections.len(),
        3,
        "the recording carries {} sections, not the three the row names",
        sections.len()
    );

    for section in &sections {
        let name = &section.name;
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {name} section's engine"
        );

        // The rig this file replays against is the one the recording names.
        assert!(
            !section.region_name.is_empty(),
            "the {name} section names no region"
        );
        assert_ne!(
            section.region_handle, 0,
            "the {name} section's handle is zero"
        );
        assert_ne!(
            section.scope,
            Uuid::nil(),
            "the {name} section's scope is nil"
        );
        // The handle is `Util.UIntsToLong` over the region's own world loc
        // (`Util.cs` 398-401 at Pin10), so the two figures agree or the rig did
        // not set the region its lines say it did.
        assert_eq!(
            section.region_handle,
            ((section.world_loc.0 as u64) << 32) | (section.world_loc.1 as u64),
            "the {} section's handle is not its world loc",
            name
        );
        assert_eq!(
            section.size,
            (256, 256),
            "the {name} section's region is not one by the pin's size"
        );
        assert_eq!(
            section.grant_mask, 4096,
            "the {name} section's script was not granted PERMISSION_TELEPORT"
        );
        assert_eq!(
            section.avatar,
            Some(section.part_owner),
            "the {name} section seated nobody"
        );
        assert!(
            !section.run_state.starts_with("(no "),
            "the {name} section's script did not finish: {}",
            section.run_state
        );

        // The row's shout question, from the recording: nothing reached the
        // owner's inbox, and the chat stream that did carry something is live,
        // so an empty inbox beside it is a fact and not two empty streams.
        assert_eq!(
            section.chat_count,
            section.says.len(),
            "the {name} section's chat count and its said lines disagree"
        );
        assert_eq!(
            section.inbox_count,
            section.inbox.len(),
            "the {name} section's inbox count and its lines disagree"
        );
        assert!(
            section.inbox.is_empty(),
            "the {name} section left an instant message"
        );
        assert_eq!(
            section.delivered_count,
            section.delivered.len(),
            "the {name} section's delivered count and its lines disagree"
        );
        assert!(
            !section.delivered.is_empty(),
            "the {name} section's chat stream carried nothing"
        );

        // The script's legs and the recording's `leg` lines are one plan: the
        // engine slept exactly what the text tells it to, leg for leg, and the
        // replay below runs on the plan's own readings.
        let planned = tt_plan(section.script(), name);
        assert_eq!(
            planned.len(),
            section.legs.len(),
            "the {name} section's script and its leg lines disagree on how many legs there are"
        );
        for (index, (leg, recorded)) in planned.iter().zip(&section.legs).enumerate() {
            assert_eq!(
                leg.sleep_ms, recorded.sleep_ms,
                "the {name} section's leg {index} sleeps {} ms in the script's text and \
                 {} ms in the engine's own leg line",
                leg.sleep_ms, recorded.sleep_ms
            );
        }

        let outcomes = tt_replay(&planned);
        let teleports: Vec<([f32; 3], [f32; 3])> = outcomes
            .iter()
            .filter_map(|outcome| match outcome {
                TtOutcome::Teleport(position, look_at) => Some((*position, *look_at)),
                _ => None,
            })
            .collect();
        let shouts: Vec<String> = outcomes
            .iter()
            .filter_map(|outcome| match outcome {
                TtOutcome::Throttled(shout) => Some(format!("Script error: {shout}")),
                TtOutcome::Landmark(landmark) => Some(tt_landmark_shout(landmark)),
                TtOutcome::Teleport(..) => None,
            })
            .collect();

        assert_eq!(
            teleports.len(),
            section.tps.len(),
            "the {name} section's replay answered {} teleports and the recording carries {}",
            teleports.len(),
            section.tps.len()
        );
        assert_eq!(
            shouts,
            section.shouts(),
            "the {name} section's shouts are not the ones the recording carries"
        );
        assert_eq!(
            teleports.len() + shouts.len(),
            planned.iter().map(|leg| leg.calls.len()).sum::<usize>(),
            "the {name} section's lines do not account for its calls"
        );

        // Every teleport went to this region, to the avatar the part's owner is,
        // and to the position and look the script's own statement carried.
        for (teleport, (position, look_at)) in section.tps.iter().zip(&teleports) {
            assert_eq!(
                teleport.handle, section.region_handle,
                "the {name} section teleported to another region's handle"
            );
            assert_eq!(teleport.agent, section.part_owner);
            assert_eq!(
                &teleport.position, position,
                "the {name} section teleported somewhere the script did not ask for"
            );
            assert_eq!(
                &teleport.look_at, look_at,
                "the {name} section teleported looking somewhere the script did not ask for"
            );
        }

        // Every shout the engine said also reached the owner through the
        // region's chat path, which is the row's question: the debug-channel
        // line is a region chat and not an instant message.
        for shout in section.shouts() {
            assert!(
                section.delivered.iter().any(|delivered| delivered == shout),
                "the {name} section's shout never reached the owner's chat stream: {shout}"
            );
        }
    }

    tt_readout();
}

/// The readout the refusals leave: the counter, and the configured and observed
/// figures on the log line, for both of the ways the bucket refuses.
fn tt_readout() {
    ferroan_diag::reset_run();
    assert_eq!(tt_hits(), 0, "reset_run left a hit on this id");

    let mut bucket = TeleportThrottle::new(0);
    for _ in 0..4 {
        assert!(bucket.allows(0, TeleportCall::Agent));
    }
    assert_eq!(tt_hits(), 0, "an answered call left a readout");

    // The call that empties the bucket reports the whole lockout it arms, on the
    // route of the function that made it.
    assert!(!bucket.allows(0, TeleportCall::Agent));
    assert_eq!(
        tt_hits(),
        1,
        "the refusal that arms the lockout did not report"
    );
    let line = tt_ring_line();
    assert_eq!(
        tt_field(&line, "configured"),
        SL_TELEPORT_LOCKOUT_MS.to_string()
    );
    assert_eq!(
        tt_field(&line, "observed"),
        SL_TELEPORT_LOCKOUT_MS.to_string(),
        "the arming refusal does not report the whole lockout: {line}"
    );
    assert_eq!(tt_field(&line, "route"), "llTeleportAgent");
    assert!(line.starts_with(&format!(
        "limit {SCRIPT_TELEPORT_THROTTLE_LOCKOUT} hard refuse "
    )));

    // The call inside the lockout reports what is left of it, on its own
    // function's route, and the figures are the ones the arithmetic gives.
    ferroan_diag::reset_run();
    assert!(!bucket.allows(5_000, TeleportCall::AgentGlobalCoords));
    assert_eq!(
        tt_hits(),
        1,
        "the refusal inside the lockout did not report"
    );
    let line = tt_ring_line();
    let left = SL_TELEPORT_LOCKOUT_MS - 5_000;
    assert_eq!(
        tt_field(&line, "observed"),
        left.to_string(),
        "the refusal inside the lockout does not report what is left of it: {line}"
    );
    assert_eq!(tt_field(&line, "route"), "llTeleportAgentGlobalCoords");
}

/// The refusals counted off the diag metrics, for this limit id alone.
fn tt_hits() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{SCRIPT_TELEPORT_THROTTLE_LOCKOUT}\",action=\"refuse\"}} "
    );
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The one recent-event line the diag render holds for this limit id.
fn tt_ring_line() -> String {
    let prefix = format!("limit {SCRIPT_TELEPORT_THROTTLE_LOCKOUT} ");
    ferroan_diag::render()
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no recent-event line for {SCRIPT_TELEPORT_THROTTLE_LOCKOUT}"))
        .to_owned()
}

/// One `key=value` field of a diag event line, read whole rather than matched as
/// a substring, so `observed=5000` is not satisfied by `observed=50000`.
fn tt_field(line: &str, key: &str) -> String {
    line.split_whitespace()
        .filter_map(|word| word.strip_prefix(&format!("{key}=")))
        .next()
        .unwrap_or_else(|| panic!("{line}: no {key} field"))
        .to_owned()
}

/// Split an LSL argument list on the commas that are neither inside a string nor
/// inside a vector literal.
fn tt_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut depth = 0i32;
    for ch in text.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                current.push(ch);
            }
            '<' if !quoted => {
                depth += 1;
                current.push(ch);
            }
            '>' if !quoted => {
                depth -= 1;
                current.push(ch);
            }
            ',' if !quoted && depth == 0 => {
                out.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_owned());
    }
    out
}

/// The three components of one vector argument, brackets stripped.
fn tt_args_words(vector: &str) -> Vec<&str> {
    let inner = vector
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or_else(|| panic!("an argument that is not a vector: {vector}"));
    inner.split(',').map(str::trim).collect()
}

/// A string argument without its quotes.
fn tt_string(arg: &str, line: &str) -> String {
    arg.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| panic!("{line}: an argument that is not a string: {arg}"))
        .to_owned()
}

/// One hex field of the recording, as text.
fn tt_text(hex: &str, line: &str) -> String {
    String::from_utf8(tt_bytes(hex, line)).unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tt_bytes(text: &str, line: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "{line}: the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| {
            u8::from_str_radix(&text[2 * i..2 * i + 2], 16)
                .unwrap_or_else(|error| panic!("{line}: {error}"))
        })
        .collect()
}

fn tt_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn tt_u64(text: &str, line: &str) -> u64 {
    text.parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tt_u32(text: &str, line: &str) -> u32 {
    text.parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tt_i32(text: &str, line: &str) -> i32 {
    text.parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tt_usize(text: &str, line: &str) -> usize {
    text.parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tt_uuid(text: &str, line: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tt_vec3(words: &[&str], line: &str) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (slot, word) in out.iter_mut().zip(words) {
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("{line}: {error}"));
    }
    out
}
