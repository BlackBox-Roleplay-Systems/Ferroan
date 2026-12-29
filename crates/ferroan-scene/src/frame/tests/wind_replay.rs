// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q463's wind and cloud recording against the pin:
//! `fixtures/script-oracle/wind.txt`, written by `tools/script-oracle` from a
//! real Phlox engine on the Tranquillity pin, replayed here on the Ferroan
//! frame through the region-start path — the entry the production region start
//! runs and the entry the bridge's part owner serves (D39: the frame owns the
//! scene state, and the script thread blocks for the answer while this frame
//! thread answers its own request loop).
//!
//! The recording holds two sections and one script. `volumes` registers the
//! pin's own `WindModule` on the scene with `[Weather]` on and one sphere in
//! its store, and the host prim at (100.6, 100.4, 50.0) — fractional on both
//! horizontal axes, so the integer sample point the pin casts to is exactly
//! 6 metres from the volume's centre, on the axis, where the true position is
//! 5.4 metres west and 0.4 north of it. The five
//! `llWind` cases walk the volume's falloff band from inside it out and past
//! its edge, and the three `llCloud` cases are the same offsets against a body
//! that reads nothing. Every non-zero wind answer carries the volume's vertical
//! velocity in its input and none of it in its output, which is the pin's
//! `wind.Z = 0f` at `LSLSystemAPI.cs` 10153, so the compare fails byte for byte
//! on the offset add, on any of the three `(int)` casts, on the volume's
//! smoothstep weight and on the dropped vertical part.
//! `no-wind-section` rezzes the same script into the same position on a region
//! ini with no `[Wind]` section at all, where the module is constructed, reads
//! no gate and never takes the region (`WindModule.cs` 106-109 at Pin10), so
//! `RequestModuleInterface` finds nothing and the pin answers its own
//! `windMod == null` arm at 10147-10148. The two sections therefore tell the
//! two wind states apart by name, and neither section's zeros are the other's.
//!
//! **No wind model plugin is in either section, and that is forced**, for the
//! reasons `tools/script-oracle/Sets/Wind.cs` states at length: the pin's
//! default model refills its 16x16 matrix from `Random.Shared` on every tick
//! (`SimpleRandomWind.cs` 85 and 95-96), `IWindModule` exposes no route to the
//! plugin or to that matrix, and the other two discovered models are wall-clock
//! or terrain driven, so the row's "on a fixed seed" cannot be recorded at the
//! pin through its own API. What the recording fixes instead is the module's
//! other deterministic input, the weather volumes, with `wind_plugin` naming a
//! plugin discovery cannot find so both sides take their own "Defaulting to no
//! wind" arm (`WindModule.cs` 153-158 at Pin10, `wind.rs` 541-548). The 16x16
//! cell lookup, its clamp and the cast are Q570's, pinned at
//! `crates/ferroan-scene/src/wind_oracle_tests.rs`.
//!
//! The rules the recording cannot carry are tested beside the replay: the gone
//! part's null-host answers, which for `llWind` are the zero vector and not a
//! refusal (`LSLSystemAPI.cs` 10145) and for `llCloud` the one constant the
//! live part gets, because that body reads neither the host, the world nor its
//! offset (10137-10141). A hidden part answers the same zero, through the
//! `part_pose` the handler resolves, and the harness cannot drive one from a
//! recording: a part derezzed before its script rezzes never runs the script,
//! and one derezzed mid-start stops the session instead of answering the call.
//! The fourth is the handler's own guard, for a call that reached it without
//! its vector: the trampoline raises first, so no LSL call has that shape and
//! the pin has no arm for one, and the refusal is the convention's and not the
//! pin's.
//!
//! `wind.lsl` is the script the recording is of and `wind-cases.txt` the name
//! and expression of every case, from the tool's one case list; the recording's
//! own `script` line ties the two to the said lines, and `wind.sha256` covers
//! the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const WIND_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note and for the volume
/// create behind the test door. The start answer itself is the region start's
/// own wait; the note rides the same channel.
const WIND_WAIT: Duration = Duration::from_secs(30);

/// The recorded part ids and item ids of the replay, distinct per section.
const WIND_VOLUMES_UUID: u128 = 0x4630_0001;
const WIND_NONE_UUID: u128 = 0x4630_0002;
const WIND_GONE_UUID: u128 = 0x4630_0009;
const WIND_ITEM_VOLUMES: u128 = 0x4630_0011;
const WIND_ITEM_NONE: u128 = 0x4630_0012;

/// The volume's creator and owner. No part of the frame carries either: the
/// store counts what one creator object holds and the frame holds no object
/// under these ids, so the create is the store's own and not the scene's.
const WIND_VOLUME_CREATOR: u128 = 0x4630_00A1;
const WIND_VOLUME_OWNER: u128 = 0x4630_00A2;

/// The rig, the numbers `tools/script-oracle/Sets/Wind.cs` writes: the host
/// position and the volume's centre, radius, falloff start, lifetime and
/// velocity. The compare against the recording fails if the two drift.
const WIND_HOST_AT: [f32; 3] = [100.6, 100.4, 50.0];
const WIND_VOLUME_CENTER: [f32; 3] = [106.0, 100.0, 50.0];
const WIND_VOLUME_RADIUS: f32 = 12.0;

/// Full strength to a quarter of the radius, then a smoothstep.
const WIND_VOLUME_FALLOFF: f32 = 0.25;

/// Ten minutes: the replay is seconds long and the store's clock only moves
/// forward, so no case can expire between the create and the read.
const WIND_VOLUME_LIFETIME: f32 = 600.0;

/// All three components non-zero, so the vertical part's drop is visible in
/// every non-zero answer and not only in the one the offset zeroes.
const WIND_VOLUME_VELOCITY: [f32; 3] = [3.0, -1.5, 2.25];

/// The plugin name the recording's `[Wind]` section sets. No discovery on
/// either side returns it, so the module is registered and answering and its
/// model contributes nothing.
const WIND_PLUGIN: &str = "FerroanRecordingHasNoWindModel";

/// One recorded section: its name, its said bytes in case order, and the
/// queue the run left.
struct WindSection {
    name: String,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_section(sections: &mut [WindSection]) -> &mut WindSection {
    sections
        .last_mut()
        .expect("a wind.txt line before any section")
}

/// The recording and its input files, every tie checked: the digest over the
/// recording, the pin, the engine, the script hash per section, and the shape —
/// two sections in the order the oracle runs them, one said line per case per
/// section, and an empty queue.
struct WindRecording {
    script: &'static str,
    cases: Vec<(String, String)>,
    sections: Vec<WindSection>,
}

impl WindRecording {
    fn section(&self, name: &str) -> &WindSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn wind_recording() -> WindRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/wind.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/wind.sha256");
    assert_eq!(
        wind_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/wind.lsl");
    let script_hash = wind_sha256(script.as_bytes());
    let cases_text = include_str!("../../../../../fixtures/script-oracle/wind-cases.txt");
    let cases: Vec<(String, String)> = cases_text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");

    let mut sections: Vec<WindSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(WIND_PIN),
                    "wind.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(WindSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "wind.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "a wind.txt section is not the recording of wind.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_section(&mut sections).says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_section(&mut sections).queue = Some(count);
            }
            _ => panic!("unknown line in wind.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        2,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["volumes", "no-wind-section"],
        "the recording's sections are not the two wind states"
    );
    for section in &sections {
        assert_eq!(
            section.says.len(),
            cases.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            cases.len()
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
    }
    WindRecording {
        script,
        cases,
        sections,
    }
}

/// One stored part for the replay: a blank part with the given uuid at the
/// given group position, holding one running LSL item when it names one.
fn wind_part(uuid: Uuid, at: [f32; 3], item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.group_position = at;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The recording's ini. `[Startup] physics = Jolt` is what
/// [`TerrainFrame::with_objects`] passes, so the frame's pose owner is the
/// same here as in the ground replay; `[Wind]` is present in one section only,
/// as the two harnesses build it; `[Weather]` is on in both, so the volume
/// store exists in both and the second section's zeros are the module's
/// absence and not the store's.
fn wind_config(wind_section: bool) -> Config {
    let wind = if wind_section {
        format!("[Wind]\nenabled = true\nwind_plugin = {WIND_PLUGIN}\n")
    } else {
        String::new()
    };
    Config::parse(&format!(
        "[Startup]\nphysics = Jolt\n{wind}[Weather]\nenabled = true\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
    ))
    .expect("the recording's ini parses")
}

/// A frame holding one group with the given parts and no heightmap: `llWind`
/// reads no terrain and `llCloud` reads nothing, so the map is the one state
/// both sections share.
fn wind_frame(wind_section: bool, parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        wind_config(wind_section),
    )
    .expect("the frame opens")
}

/// Creates the recording's sphere volume on the frame's own wind module,
/// through the `#[cfg(test)]` `Request::WindVolume` door in `frame.rs`, and
/// returns the handle the store gave. The pin's rig does the same create at
/// `WindVolumeStore.cs` 55-80 through `IWindModule.WindVolumes`
/// (`WindModule.cs` 634 at Pin10); a refused spec answers its negative
/// `WindVolumeError` code and stores nothing, which the tests below fail on.
fn create_wind_volume(frame: &TerrainFrame) -> i32 {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::WindVolume {
            spec: crate::wind_volumes::WindVolumeSpec {
                shape: crate::wind_volumes::WindVolumeShape::Sphere,
                center: WIND_VOLUME_CENTER,
                radius: WIND_VOLUME_RADIUS,
                falloff_start: WIND_VOLUME_FALLOFF,
                height: 0.0,
                lifetime_seconds: WIND_VOLUME_LIFETIME,
                velocity: WIND_VOLUME_VELOCITY,
            },
            creator: Uuid::from_u128(WIND_VOLUME_CREATOR),
            owner: Uuid::from_u128(WIND_VOLUME_OWNER),
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(WIND_WAIT)
        .expect("the frame did not answer the volume create")
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39).
fn start_wind_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the region start is accepted")
        .blocking_wait()
        .expect("the region start answers");
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    let notes = match rx.recv_timeout(WIND_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(WIND_WAIT)
        .expect("the frame did not answer")
}

/// The one-vector args every wind and cloud call carries: the offset shape the
/// bindings send.
fn wind_args(vector: [f32; 3]) -> SceneArgs {
    SceneArgs {
        vectors: vec![vector],
        ..SceneArgs::default()
    }
}

/// Every said line against the recording, byte for byte, each one named by its
/// case: the answer, the channel and the order are all the pin's.
fn assert_says(what: &str, cases: &[(String, String)], got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        cases.len(),
        "the {what} section's says do not line up with the case list"
    );
    for (((name, _expr), say), want) in cases.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The float answer's bits against the expected value: `==` on floats cannot
/// tell a negative zero from a positive one, and the pin's cloud answer is the
/// positive zero its literal is.
fn assert_float_bits(answer: &SceneAnswer, want: f32) {
    let SceneAnswer::Value(SceneValue::Float(got)) = answer else {
        panic!("the answer is not a float: {answer:?}");
    };
    assert_eq!(
        got.to_bits(),
        want.to_bits(),
        "the float's bits differ from the pin's"
    );
}

/// The vector answer's bits against the expected components, every one of the
/// three — the dropped vertical part's positive zero included.
fn assert_vector_bits(answer: &SceneAnswer, want: [f32; 3]) {
    let SceneAnswer::Value(SceneValue::Vector(got)) = answer else {
        panic!("the answer is not a vector: {answer:?}");
    };
    for (index, (component, expected)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            component.to_bits(),
            expected.to_bits(),
            "component {index} differs from the pin's"
        );
    }
}

/// The volumes section: the pin's wind module answering with one sphere in its
/// store, the host at (100.6, 100.4, 50.0), and all eight cases — the five
/// wind offsets across the falloff band and past the edge, and the three cloud
/// offsets against the constant.
#[test]
fn the_volumes_section_matches_the_phlox_recording() {
    let recording = wind_recording();
    let section = recording.section("volumes");
    let uuid = Uuid::from_u128(WIND_VOLUMES_UUID);
    let frame = wind_frame(
        true,
        vec![wind_part(uuid, WIND_HOST_AT, Some(WIND_ITEM_VOLUMES))],
    );
    let handle = create_wind_volume(&frame);
    assert!(
        handle > 0,
        "the recording's wind volume was refused with handle {handle}"
    );
    let (says, notes) = start_wind_script(&frame, uuid, WIND_ITEM_VOLUMES, recording.script);
    assert_says("volumes", &recording.cases, &says, &section.says);
    assert_says("volumes sink", &recording.cases, &notes, &section.says);
}

/// The no-wind-section: the same script rezzed into the same position on a
/// frame whose ini carries no `[Wind]` section, so the module is constructed,
/// reads no gate and never takes the region. Every wind case is the zero
/// vector — all three positive zeros, the pin's `Vector3.Zero` — and every
/// cloud case the constant.
#[test]
fn the_no_wind_section_matches_the_phlox_recording() {
    let recording = wind_recording();
    let section = recording.section("no-wind-section");
    let uuid = Uuid::from_u128(WIND_NONE_UUID);
    let frame = wind_frame(
        false,
        vec![wind_part(uuid, WIND_HOST_AT, Some(WIND_ITEM_NONE))],
    );
    let (says, notes) = start_wind_script(&frame, uuid, WIND_ITEM_NONE, recording.script);
    assert_says("no-wind-section", &recording.cases, &says, &section.says);
    assert_says(
        "no-wind-section sink",
        &recording.cases,
        &notes,
        &section.says,
    );
}

/// The pin's null-host rule (D181) that no recording can carry: a scene call
/// whose part is gone — the owner names no live part, in either owner shape —
/// answers what the pin's null host answers for each of the two functions.
/// `llWind` answers the zero vector and throws nowhere (`LSLSystemAPI.cs`
/// 10145), the opposite of Q462's environment names, whose null host throws on
/// `.OwnerID`; `llCloud` answers the one constant, because its body reads
/// neither host nor world nor offset (10137-10141). The volume stays in the
/// store here, so the zero is the host's absence and not the wind's.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let live = Uuid::from_u128(WIND_VOLUMES_UUID);
    let gone = Uuid::from_u128(WIND_GONE_UUID);
    let frame = wind_frame(true, vec![wind_part(live, WIND_HOST_AT, None)]);
    let handle = create_wind_volume(&frame);
    assert!(
        handle > 0,
        "the recording's wind volume was refused with handle {handle}"
    );

    // `llWind` on a UUID no part carries: the null host's zero vector.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_WIND,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: wind_args([0.0, 0.0, 0.0]),
        },
    );
    assert_vector_bits(&answer, [0.0, 0.0, 0.0]);

    // The same on a local id no live part carries: through the other owner
    // shape's resolution.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_WIND,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Local(4242),
            item: None,
            args: wind_args([0.0, 0.0, 0.0]),
        },
    );
    assert_vector_bits(&answer, [0.0, 0.0, 0.0]);

    // `llCloud` on the same gone part: the constant, which reads no host.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_CLOUD,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: wind_args([1.0, 2.0, 3.0]),
        },
    );
    assert_float_bits(&answer, 0.0);

    // And the same constant on the live part at an offset far outside the
    // region, where a handler that consulted the world, the host or the offset
    // would not answer it.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_CLOUD,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: wind_args([-500.0, 500.0, 0.0]),
        },
    );
    assert_float_bits(&answer, 0.0);
}

/// The handler's guard for a call that reached it without its vector, and the
/// one rule here no recording can carry in the other direction: the trampoline
/// reads the offset through `luaL_checkvector`
/// (`crates/ferroan-scripting/src/executor.cpp` 2685-2694) and
/// raises before `scene_invoke`, so no LSL call has this shape, the pin has no
/// arm for it, and the answer is a refusal and not the pin's zero vector — a
/// zero would read to a script as a region with no wind rather than as a call
/// the bridge could not have built. Only a `SceneCall` posted straight at the
/// frame has it, which is what this posts: a live part, the recording's volume
/// in the store, and the vectors cleared off an otherwise whole call, the shape
/// `move_hover_buoyancy.rs` uses for `llMoveToTarget`'s same arm.
#[test]
fn a_call_without_its_vector_is_a_refusal() {
    let live = Uuid::from_u128(WIND_VOLUMES_UUID);
    let frame = wind_frame(true, vec![wind_part(live, WIND_HOST_AT, None)]);
    let handle = create_wind_volume(&frame);
    assert!(
        handle > 0,
        "the recording's wind volume was refused with handle {handle}"
    );
    let mut call = SceneCall {
        func: SCENE_WIND,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(live),
        item: None,
        args: wind_args([0.0, 0.0, 0.0]),
    };
    // The same call whole answers a value, so the refusal below is the missing
    // vector's and not a part that is not there or a handler that reads no
    // argument. What it answers is the volumes section's business; that it is
    // a value is this one's.
    assert!(
        matches!(
            scene_call_answer(&frame, call.clone()),
            SceneAnswer::Value(_)
        ),
        "the live part did not answer a wind"
    );
    call.args.vectors.clear();
    assert_eq!(
        scene_call_answer(&frame, call),
        SceneAnswer::Failed("llWind arrived without its vector".into()),
        "the missing-vector arm is not the refusal"
    );
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn wind_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
