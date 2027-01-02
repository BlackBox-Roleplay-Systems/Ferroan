// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q474's (P4.G8.11) damage and health recording against the pin:
//! `fixtures/script-oracle/damage-health.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame and script thread.
//!
//! # What the recording holds
//!
//! Ten sections, each its own harness at the pin so no section's worn script,
//! presence or region setting reaches the next:
//!
//! * `scene` — the three defaults the sections below turn: the region's
//!   `AllowDamage` false (`RegionSettings.cs` 148), a fresh presence's health,
//!   and `Invulnerable` true (`ScenePresence.cs` 598).
//! * `set-damage` — `llSetDamage(40.0)` from the CHILD of a two-part linkset.
//!   The write lands on the root, because `SceneObjectGroup.Damage` is
//!   `m_rootPart.Damage` (`SceneObjectGroup.cs` 2069-2074) and `PrimSetDamage`
//!   clamps to 0..100 (`LSLSystemAPI.cs` 6708-6713); the child's own `m_damage`
//!   stays -1.0 (`SceneObjectPart.cs` 359).
//! * `set-damage-clamp-low` / `-high` — the clamp's two ends, -5.0 to 0 and
//!   250.0 to 100.
//! * `get-health` — `llGetHealth`'s three answers and the two that are not: a
//!   present root agent's health, a key the engine's parser refuses
//!   (`LSLSystemAPI.cs` 20126-20127), an absent presence (20128-20130), and the
//!   same presence answered -1 while it is a child agent and its own health once
//!   it is not (20129's `IsChildAgent`, `ScenePresence.cs` 1001). The read
//!   carries no gate at all, so it answers on a region whose `AllowDamage` is
//!   false.
//! * `damage-enabled` — `AllowDamage` true, `llDamage(target, 10.0, 0)` from a
//!   plain prim against an adjusting `on_damage` on the worn attachment: 4.0
//!   lands, so the health is 96.0, and `final_damage` follows the adjusted
//!   amount (`PhloxEngine.cs` 1906).
//! * `set-health` — the absolute form twice: 50.0 from 100.0 is a damage of
//!   50.0 and 75.0 from 50.0 is a damage of -25.0, which heals.
//!   `LSLSystemAPI.cs` 20170 turns the health it is given into
//!   `sp.Health - health` and hands that to `ApplyDamage`.
//! * `damage-disabled` — `AllowDamage` false: the call is a silent no-op
//!   (`LSLSystemAPI.cs` 21741), so the worn script says nothing, the health does
//!   not move and no health is sent.
//! * `adjust-outside` — `llAdjustDamage` outside a handler shouts `ShoutError`
//!   on `DEBUG_CHANNEL` (`LSLSystemAPI.cs` 20146-20150, `SlConst.cs` 77), and
//!   the synchronous shim (`SyscallShim.cs` 6812-6818) means the script's own
//!   next line runs after it.
//! * `adjust-range` — the two silent refusals inside a real handler, an index at
//!   the batch's length and a negative one (`LSLSystemAPI.cs` 20152), which
//!   leave the 10.0 to land unadjusted.
//!
//! Every `said` line is compared byte for byte, on its own channel, in the
//! pin's order, and every `health`, `root-damage` and `script` line against a
//! read this row's own production path answers. The ten LSL sources are the
//! set's `Inputs`, read beside the recording, and each recorded `script` line is
//! checked against the SHA-256 of the source it names — so a recording of a
//! different script, or a source that drifted from the one a section ran, fails
//! here by name. All ten sources are tied that way: the nine sections that run a
//! script record the thirteen hashes between them, in the order the section rez's
//! them, and `scene` records none because it runs none.
//!
//! # Three rigs, and why
//!
//! The sections split on one fact: **no production `Request` wears a prim.**
//! `Scene::add_attachment` is the only writer of a presence's attachment list
//! and it is not reachable from outside `crate::frame`, so the region has no
//! door to a worn delivery. The sections that need the
//! scene bridge — `set-damage` and its two clamps, whose scripts call
//! `llSetDamage`, and `get-health` and `adjust-outside`, whose scripts read
//! health and shout — run on a real [`TerrainFrame`], started through
//! `start_region_script`, the entry the production region start runs, and their
//! calls answered on the frame's own request channel. The four sections that
//! need a worn handler — `damage-enabled`, `set-health`, `damage-disabled` and
//! `adjust-range` — run on a raw [`Scene`] built the way `health_damage.rs`'s
//! `damaged_scene` builds one, with the prim seated by `add_attachment` and
//! [`Scene::ll_damage`] / [`Scene::ll_set_health`] driven directly, the lane
//! worker's two steps beside them through [`dh_wait_and_land`]. Those two
//! are the frame half of the lane bodies and not the lane path: they are what
//! the bodies reach, called from the test rather than from a script.
//!
//! So a third rig sits beside the two, and it is the only one that crosses the
//! lane. **Five** tests put caller sources on the frame rig through
//! `start_region_script`, raise the touch, and let `llSetHealth` and `llDamage`
//! leave LSL and reach the scene over `Request::LlSetHealth` and
//! `Request::LlDamage`: the recording's own `healer-50` and `damager`, this
//! replay's own refused-key text, this replay's own source past the f32 range,
//! and this replay's own `on_damage` handler that scene-calls and then adjusts,
//! seated on the presence through the test-only `Request::Wear` and
//! [`dh_wear`]. That rig reaches the registration and installs nothing
//! of its own: [`dh_frame`] opens a real [`TerrainFrame`] whose worker spawns
//! `run::run`, and `run.rs` installs
//! `scene_damage_health::damage_lane_factory` on the script thread it creates
//! there (`run.rs` 233-239); the thread then registers `llDamage` and
//! `llSetHealth` per session at region start (`thread.rs` 6596-6602). A test
//! that registered a factory of its own would prove the bodies and not the
//! wiring, and none here does.
//!
//! The door's wait is the pin's, and it is the lane worker's. `ApplyDamage`
//! posts `on_damage` and then blocks in the bound `PhloxEngine.cs` 1888 runs —
//! `posted > 0 && canWait && !done.Wait(...)`, held out of the door as
//! `crate::health::wait_for_damage_handlers` — while the posted handler answers,
//! and a handler only runs on a drive. So the worn sections drive the
//! script thread on a second thread while the call is made, which is the shape
//! the pin's harness has: the scheduler runs the handler while the door waits.
//!
//! Which thread holds that bound is this row's own question and the pin answers
//! it from the C#: `OnAvatarDamage` blocks the thread that raised the damage,
//! and for `llDamage` and `llSetHealth` that thread is the scheduler's pool
//! worker under `Task.Run(DrainAsyncQueue)` (`PhloxExecutionScheduler.cs`
//! 3480-3497) and not the script thread 1877 skips the wait for. So the frame
//! thread runs the door's raise half and returns to its loop, the lane worker
//! waits, and a second request lands the batch. A door that waited on the frame
//! instead would deadlock its own handler: a worn script's scene call is
//! answered only by the loop the frame is inside, so the bound would expire with
//! the handler parked on it and the batch would land unadjusted.
//! `the_lane_answers_a_handler_that_scene_calls_before_the_batch_lands` is the
//! test that says so, and its witness is the handler's own read — `read 100`
//! before the batch lands, `read 96` after.
//!
//! A delivery that posted nothing, or a gate that refused the call before the
//! door, never signals and the batch lands unadjusted, so the health line goes
//! red.
//!
//! # What this replay does NOT compare, and why
//!
//! * **`sends` and `send`, for the calls the raw rig drives.** Those are the
//!   `HealthMessage` the pin's `ControllingClient.SendHealth` writes
//!   (`ScenePresence.cs` 5848), and in Ferroan they are the
//!   `AvatarPacket::Health` on a viewer's feed. A raw [`Scene`] holds no viewer —
//!   `Scene::send` looks the agent up in `scene.viewers` and drops the packet
//!   when there is none — and wearing a prim is what forces the raw scene, so
//!   the two cannot be had together there. The lane rig can, because a frame
//!   holds a viewer, and it compares the three sends its own calls produce:
//!   `set-health`'s `send 50`, `adjust-range`'s `send 90` and — over
//!   `Request::LlDamage` against a worn handler that adjusts, which is the one
//!   adjusted amount a lane call produces — `damage-enabled`'s `send 96`, each
//!   as the bits the script named. Still not compared is `set-health`'s second
//!   call (`send 75`), which needs a second caller prim seated and touched in
//!   step. Those numbers are not lost either: each also records the same
//!   value as its `health` line, which this replay does compare, and the
//!   viewer's own notification is Q572's, proven in `health_damage.rs`'s
//!   `the_door_lands_through_the_frame_and_sends_the_health_message`.
//! * **`runstate`, for the sections the raw rig drives.** The pin reads
//!   `RunStateOf(item)` off the caller's script — the prim whose `touch_start`
//!   raised the call. The raw rig drives the two scene bodies directly, so there
//!   is no caller session to read a state off. The lane rig has one and reads
//!   it: `set-health`'s `Waiting` beside `health 50`, and the same state for the
//!   refused key and for the damager, where those sections record none. Not
//!   compared are `damage-enabled`'s, `damage-disabled`'s, and `set-health`'s
//!   second. The completion the run state witnesses is witnessed instead by the
//!   door's two replies: both lane bodies block on the frame's raise-half reply
//!   and then on the landing's, so a call this replay makes has returned by the
//!   time it reads the health. Where a session *is* held — the worn handler, the
//!   scene-calling handler and the shouter on the frame rig — its run state is
//!   compared against `RunState::Waiting`, the pin's own spelling, and the two
//!   the lane rig holds are read through [`dh_await_runstate`] because the
//!   resume reaches the session on the script thread's own pass, which is a
//!   later instant than the announcement.
//! * **The scene-calling handler's own four says.** `DamageHealth.cs` records no
//!   handler that makes a scene call inside `on_damage`, so
//!   [`dh_lane_scene_call_hud_src`] is this replay's own text and `read 100` is
//!   this replay's own expectation; what the recording supplies to that test is
//!   the section's gate, its two script hashes, `health 96`, `sends 1` and
//!   `send 96`. The pin's half of the property the read witnesses is
//!   `PhloxEngine.cs` 1888's bound running on the raiser's own thread, which for
//!   the two deferred calls is the pool worker and not the script thread.
//! * **`int_arg`'s narrowing.** `llDamage`'s third argument crosses as an `i32`
//!   narrowed the way a C# `(int)` cast narrows it, and nothing in the landing
//!   path reads the damage type, so a mis-narrowed one lands the same health and
//!   the lane tests cannot see it. What they do see is the arguments' order: a
//!   body reading the wrong index faults the session, and a wrong float moves
//!   the announcement.
//! * **The presence's health after the landing, as an exact value.** The pin's
//!   heal tick (`ScenePresence.cs` 1344-1358, held at `health.rs` 422-443) adds
//!   `heal_rate * frame_time` — 0.5 × 0.0909, so 0.04545 — on every frame after
//!   the health leaves the default, and the frame loop runs on its own thread
//!   while a test waits for the door's announcement. Reading the presence then
//!   answers 50.04545 where the pin recorded 50. That measurement is what moved
//!   the exact witness off the scene-call read and onto the `AvatarPacket::Health`
//!   the door writes at the landing, before any tick; the scene-call read is kept
//!   for direction only. The pin's harness reads at its settle with no frames in
//!   between, which is why its line is the round number.
//! * **The refused key's source, and the request it did not make.**
//!   `DamageHealth.cs` records one refused key and it rides `llGetHealth`, a
//!   scene call and not a lane one, so the lane's refusal runs on
//!   `DH_LANE_REFUSED_SRC`, this replay's own text, and no recording line
//!   witnesses it; the pin's half of the property is `LSLSystemAPI.cs`
//!   20159-20160's `UUID.TryParse` return. And the frame exposes no request
//!   counter while the body returns before the send, so "no request was made" is
//!   witnessed by the health not moving and nothing being announced over a
//!   window longer than the door's bound wait. One limit follows, stated rather
//!   than hidden: an implementation that accepted a refused key and resolved it
//!   to some OTHER uuid would also land nothing here, so the mutation for this
//!   property maps the refusal onto the presence the script named — the only
//!   acceptance this rig can see.
//! * **`child-damage`** (`set-damage`). Ferroan stores no per-part damage:
//!   `StoredScene::set_part_damage` resolves the local id to its ROOT and writes
//!   there alone, so the pin's `child.m_damage == -1.0` is the absence of a
//!   write rather than a value any accessor answers. What is comparable is that
//!   the child resolves to the same root — `part_damage` on the child's id reads
//!   the root's value — and that is asserted, beside the root's own read.
//! * **`group-damage`** (`set-damage`). `SceneObjectGroup.Damage` *is*
//!   `m_rootPart.Damage`, so the line is the same fact as `root-damage`; the
//!   replay asserts the two recorded lines agree and compares the root read
//!   once, rather than comparing one read against itself twice.
//! * **The caller's own completion, on the raw rig.** `DamageHealth.cs` records
//!   no say after `llDamage` because a say there would race the `final_damage`
//!   post for the scheduler's next pass, and witnesses the caller's completion
//!   by its run state instead. The raw rig has no caller session, so neither
//!   witness is available there and the `runstate` bullet above is what stands
//!   in for it. The lane rig has one and reads it.
//! * **The scene's collision damage.** The pin reads the same `Damage` value
//!   through `PrimDamage` (`LSLSystemAPI.cs` 6716) for the collision path, and
//!   Ferroan's collision batch takes its contacts from a caller callback, so no
//!   row of this recording exercises it. `StoredScene::part_damage`'s own comment
//!   records the two rows that read it (`PRIM_DAMAGE` is Q504's,
//!   `llDetectedDamage` is Q493's) and neither is merged.
//!
//! The pin is `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (REFERENCES.md,
//! `OpenSim-Tranquillity`), and every C# line number above was read in the
//! clean pinned checkout REFERENCES.md names.

use super::*;
use crate::frame::scene_damage_health::DamageWait;
use crate::health::HEALTH_DEFAULT;
use ferroan_scripting::{
    DetectRecord, DetectVars, ObjectEvent, ObjectPost, RegionNote, RunState, SceneArgs,
    SceneBridge, StartRouting,
};
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const DH_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a frame answer.
const DH_WAIT: Duration = Duration::from_secs(60);

/// The frozen clock's base, as the pose replay's is: every drive steps forward
/// from it.
const DH_BASE_MS: u64 = 5_000;

/// The two keys the set's own LSL text names. They are not the replay's choice:
/// `llGetHealth` parses the text the reader script carries, so the presence is
/// logged in under the first and the second is the one no presence answers for.
const DH_TARGET_TEXT: &str = "00000000-0000-0000-0000-000000005801";
const DH_ABSENT_TEXT: &str = "00000000-0000-0000-0000-000000005802";

/// The ids the replay's own rig names. The recording prints none of them; what
/// they have in common with the run's is the shape — one owner, a two-part
/// linkset, and one prim per role the set's `Inputs` name.
const DH_OWNER: u128 = 0x474_0000_0000_0000_0001;
const DH_LINK_ROOT: u128 = 0x474_0000_0000_0000_0010;
const DH_LINK_CHILD: u128 = 0x474_0000_0000_0000_0011;
const DH_CLAMP_LOW_PART: u128 = 0x474_0000_0000_0000_0012;
const DH_CLAMP_HIGH_PART: u128 = 0x474_0000_0000_0000_0013;
const DH_READER_PART: u128 = 0x474_0000_0000_0000_0014;
const DH_DAMAGER_PART: u128 = 0x474_0000_0000_0000_0015;
const DH_HUD_PART: u128 = 0x474_0000_0000_0000_0016;
const DH_HEALER_PART: u128 = 0x474_0000_0000_0000_0017;
const DH_HEALER2_PART: u128 = 0x474_0000_0000_0000_0018;
const DH_SHOUTER_PART: u128 = 0x474_0000_0000_0000_0019;
const DH_ITEM: u128 = 0x474_0000_0000_0000_0100;
const DH_SHOUTER_ITEM: u128 = 0x474_0000_0000_0000_0101;
const DH_CLAMP_LOW_ITEM: u128 = 0x474_0000_0000_0000_0102;
const DH_CLAMP_HIGH_ITEM: u128 = 0x474_0000_0000_0000_0103;
const DH_READER_ITEM: u128 = 0x474_0000_0000_0000_0104;
const DH_HUD_ITEM: u128 = 0x474_0000_0000_0000_0105;
const DH_HEALER_ITEM: u128 = 0x474_0000_0000_0000_0106;
const DH_HEALER2_ITEM: u128 = 0x474_0000_0000_0000_0107;
const DH_DAMAGER_ITEM: u128 = 0x474_0000_0000_0000_0108;

/// The refused-key source the lane test runs, and it is this replay's own and
/// not the recording's. `DamageHealth.cs` records one refused key and it rides
/// `llGetHealth`, which is a scene call and not a lane one, so the lane's
/// refusal has no recorded line to replay and no fixture to read. The text is
/// the set's own refused key — `"not-a-key"`, the one `damage-health-reader.lsl`
/// carries — and the call is the one the set's `healer-50` makes, with the key
/// swapped for it.
const DH_LANE_REFUSED_SRC: &str = r#"default
{
    touch_start(integer number)
    {
        llSetHealth("not-a-key", 50.0);
    }
}"#;

/// This replay's own third lane source, and not a recording line: the set's
/// `damage-health-hud.lsl` says, adjusts and says again and makes **no scene
/// call**, so no line of `damage-health.txt` witnesses what a handler that reads
/// the scene from inside `on_damage` does while the door's wait is running. The
/// text is that handler with one line inserted between the count and the
/// adjustment — `llGetHealth` of the presence the damage is landing on, the read
/// the section's own `damage-health-reader.lsl` makes and its
/// `(string)((integer)...)` spelling kept, which is what records `target 100` —
/// so the same section runs with a handler that needs the frame answered.
///
/// The read is the witness of the **ordering**, and not merely of the call. A
/// handler that reads before the batch lands reads `100`, the health before the
/// amount; one that reads after the bound expired reads `96`, the health the
/// unadjusted amount already left. The adjustment's own landing — 96.0 and not
/// 90.0 — is the outcome the same split produces, and both are asserted.
fn dh_lane_scene_call_hud_src() -> String {
    format!(
        r#"default
{{
    on_damage(integer number)
    {{
        llSay(0, "on_damage " + (string)number);
        llSay(0, "read " + (string)((integer)llGetHealth("{}")));
        llAdjustDamage(0, 4.0);
        llSay(0, "adjusted");
    }}
    final_damage(integer number)
    {{
        llSay(0, "final_damage " + (string)number);
    }}
}}
"#,
        DH_TARGET_TEXT
    )
}

/// This replay's own second lane source, and not a recording line: the set's
/// ten scripts carry in-range amounts, so nothing in `damage-health.txt`
/// witnesses what a script number past the f32 range does on the way across the
/// wire. `1e300` is outside `f32`'s range as an `LSL` literal, and the pin
/// narrows a script number through `Convert.ToSingle` — the fall-through arm of
/// `ConvToFloat` (`InWorldz.Phlox/Glue/SyscallShim.cs` 65-72, measured to answer
/// `Infinity` for `1e300` on .NET 10.0.15 by
/// [the Q432d probe](../../../../../docs/found/Q432d.md), whose witness
/// `crates/ferroan-scripting/tests/pen_color_replay.rs`
/// `an_alpha_past_the_float_range_answers_the_clamps_byte` carries). Ferroan's
/// lane narrows through `narrow_to_float` (`executor.cpp`), which answers the
/// same infinity, and the door floors the health at zero.
fn dh_lane_huge_src() -> String {
    format!(
        "default\n{{\n    touch_start(integer number)\n    {{\n        llDamage(\"{DH_TARGET_TEXT}\", 1e300, 0);\n    }}\n}}\n"
    )
}

/// The set's ten sources, named by role as `DamageHealth.cs`'s `Inputs` name
/// them, read beside the recording.
const DH_SRC_LINK_CHILD: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-link-child.lsl");
const DH_SRC_CLAMP_LOW: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-clamp-low.lsl");
const DH_SRC_CLAMP_HIGH: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-clamp-high.lsl");
const DH_SRC_READER: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-reader.lsl");
const DH_SRC_DAMAGER: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-damager.lsl");
const DH_SRC_HUD: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-hud.lsl");
const DH_SRC_RANGE_HUD: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-range-hud.lsl");
const DH_SRC_HEALER_50: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-healer-50.lsl");
const DH_SRC_HEALER_75: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-healer-75.lsl");
const DH_SRC_SHOUTER: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-shouter.lsl");

/// Every role the set names, in `Inputs`' order.
const DH_ROLES: [&str; 10] = [
    "link-child",
    "clamp-low",
    "clamp-high",
    "reader",
    "damager",
    "hud",
    "range-hud",
    "healer-50",
    "healer-75",
    "shouter",
];

/// One role's source, by the name `DamageHealth.cs`'s `Inputs` gives it.
fn dh_lsl(role: &str) -> &'static str {
    match role {
        "link-child" => DH_SRC_LINK_CHILD,
        "clamp-low" => DH_SRC_CLAMP_LOW,
        "clamp-high" => DH_SRC_CLAMP_HIGH,
        "reader" => DH_SRC_READER,
        "damager" => DH_SRC_DAMAGER,
        "hud" => DH_SRC_HUD,
        "range-hud" => DH_SRC_RANGE_HUD,
        "healer-50" => DH_SRC_HEALER_50,
        "healer-75" => DH_SRC_HEALER_75,
        "shouter" => DH_SRC_SHOUTER,
        other => panic!("the set names no script role {other:?}"),
    }
}

/// One role's source hashed the way the recording's `script` line hashes it:
/// `Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source)))`.
fn dh_script_hash(role: &str) -> String {
    dh_sha256(dh_lsl(role).as_bytes())
}

// ── The recording ────────────────────────────────────────────────────────────

/// One recorded section. Every key is an `Option` or a `Vec` rather than a
/// field, because three keys repeat inside one section — `set-health` writes
/// `health` and `runstate` twice — and the order they arrive in is the pin's.
struct DhSection {
    name: String,
    engine: String,
    allow_damage: Option<bool>,
    invulnerable: Option<bool>,
    scripts: Vec<String>,
    says: Vec<(i32, Vec<u8>)>,
    said_count: Option<usize>,
    damages: Vec<(String, f32)>,
    health: Vec<f32>,
    runstate: Vec<String>,
    send_count: Option<usize>,
    sends: Vec<f32>,
}

impl DhSection {
    /// One recorded damage value by the key's own text.
    fn damage(&self, key: &str) -> Option<f32> {
        self.damages
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| *value)
    }

    /// The section's `said` lines as text, for a failure message that can name
    /// the line that differed.
    fn say_texts(&self) -> Vec<String> {
        self.says
            .iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect()
    }
}

/// The parsed recording: the ten sections in `Record`'s order.
struct DhRecording {
    sections: Vec<DhSection>,
}

impl DhRecording {
    /// One section by name.
    fn section(&self, name: &str) -> &DhSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("damage-health.txt holds no {name} section"))
    }
}

/// The recording and its digest and its ten sources, every tie checked: the
/// digest over the recording's own bytes, the pin, the engine, the ten sections
/// in `Record`'s order, each section's engine, and every `script` line against
/// the SHA-256 of the source the section's role names.
fn dh_recording() -> DhRecording {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/damage-health.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/damage-health.sha256");
    assert_eq!(
        dh_sha256(bytes),
        digest.trim(),
        "damage-health.sha256 does not cover the recording"
    );

    // Every role the set names carries a source. The file-per-role is what ties
    // a recorded `script` line to the bytes a section ran, so an empty file
    // would hash to something and still prove nothing.
    for role in DH_ROLES {
        assert!(
            !dh_lsl(role).is_empty(),
            "the set's {role} source is empty, so its hash proves nothing"
        );
    }

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut engine = String::new();
    let mut sections: Vec<DhSection> = Vec::new();

    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        // The two header lines come before any section, so the section the line
        // belongs to is read inside the arms that have one and not before the
        // match: `pin` and the header's `engine` would panic on it.
        let (key, rest) = match words.split_first() {
            Some((first, rest)) => (*first, rest),
            None => ("", &[] as &[&str]),
        };
        match key {
            "pin" => {
                assert_eq!(rest.len(), 1, "a pin line has extra words: {line}");
                pin = rest[0].to_owned();
            }
            // The header's engine line comes before any section; every section
            // then names the engine its own harness ran.
            "engine" => {
                assert_eq!(rest.len(), 1, "an engine line has extra words: {line}");
                if sections.is_empty() {
                    engine = rest[0].to_owned();
                } else {
                    dh_current(&mut sections, line).engine = rest[0].to_owned();
                }
            }
            "section" => {
                assert_eq!(rest.len(), 1, "a section line has extra words: {line}");
                sections.push(DhSection {
                    name: rest[0].to_owned(),
                    engine: String::new(),
                    allow_damage: None,
                    invulnerable: None,
                    scripts: Vec::new(),
                    says: Vec::new(),
                    said_count: None,
                    damages: Vec::new(),
                    health: Vec::new(),
                    runstate: Vec::new(),
                    send_count: None,
                    sends: Vec::new(),
                });
            }
            "allow-damage" => {
                dh_current(&mut sections, line).allow_damage =
                    Some(dh_bool(rest, "allow-damage", line))
            }
            "invulnerable" => {
                dh_current(&mut sections, line).invulnerable =
                    Some(dh_bool(rest, "invulnerable", line))
            }
            "script" => {
                assert_eq!(rest.len(), 1, "a script line has extra words: {line}");
                dh_current(&mut sections, line)
                    .scripts
                    .push(rest[0].to_owned());
            }
            "said" => {
                assert_eq!(rest.len(), 2, "a said line has extra words: {line}");
                let channel: i32 = rest[0]
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                dh_current(&mut sections, line)
                    .says
                    .push((channel, dh_hex_decode(rest[1])));
            }
            "said-count" => {
                dh_current(&mut sections, line).said_count =
                    Some(dh_count(rest, "said-count", line))
            }
            "root-damage" | "child-damage" | "group-damage" => {
                dh_current(&mut sections, line)
                    .damages
                    .push((key.to_owned(), dh_float(rest, key, line)));
            }
            "health" => dh_current(&mut sections, line)
                .health
                .push(dh_float(rest, "health", line)),
            "runstate" => {
                assert_eq!(rest.len(), 1, "a runstate line has extra words: {line}");
                dh_current(&mut sections, line)
                    .runstate
                    .push(rest[0].to_owned());
            }
            "sends" => {
                dh_current(&mut sections, line).send_count = Some(dh_count(rest, "sends", line))
            }
            "send" => dh_current(&mut sections, line)
                .sends
                .push(dh_float(rest, "send", line)),
            other => panic!("unknown line in damage-health.txt: {other:?}"),
        }
    }

    assert_eq!(
        pin, DH_PIN,
        "damage-health.txt is not the recording at the pin"
    );
    assert_eq!(engine, "InWorldz.Phlox", "the recording ran on {engine}");
    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        [
            "scene",
            "set-damage",
            "set-damage-clamp-low",
            "set-damage-clamp-high",
            "get-health",
            "damage-enabled",
            "set-health",
            "damage-disabled",
            "adjust-outside",
            "adjust-range",
        ],
        "damage-health.txt's sections are not the set's ten in Record's order"
    );
    for section in &sections {
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {} section ran on {}",
            section.name, section.engine
        );
        assert_eq!(
            section.sends.len(),
            section.send_count.unwrap_or(0),
            "the {} section's send lines do not match its sends count",
            section.name
        );
    }
    DhRecording { sections }
}

/// The section the parse is filling. Every line but the two header ones belongs
/// to the section above it, as the pose replay's `pose_current` is.
fn dh_current<'a>(sections: &'a mut [DhSection], line: &str) -> &'a mut DhSection {
    sections
        .last_mut()
        .unwrap_or_else(|| panic!("a damage-health.txt line before any section: {line}"))
}

/// The one value a two-word line holds, as a bool.
fn dh_bool(rest: &[&str], key: &str, line: &str) -> bool {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    match rest[0] {
        "true" => true,
        "false" => false,
        other => panic!("a {key} line holds {other:?}, not a bool"),
    }
}

/// The one value a two-word line holds, as a count.
fn dh_count(rest: &[&str], key: &str, line: &str) -> usize {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    rest[0]
        .parse()
        .unwrap_or_else(|error| panic!("a {key} count is not a number: {error}"))
}

/// The one value a two-word line holds, as the `F` round-trip float the set
/// writes health and damage with.
fn dh_float(rest: &[&str], key: &str, line: &str) -> f32 {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    rest[0]
        .parse()
        .unwrap_or_else(|error| panic!("a {key} value is not a number: {error}"))
}

/// One recorded `said` line's hex, decoded over the **bytes** and not over
/// string offsets, as the pose replay's is: a byte-offset slice into a `str`
/// panics with "not a char boundary" when an offset lands inside a multi-byte
/// character, which names nothing about the token.
fn dh_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

fn dh_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Every say a drive handed over, in order, as `(channel, message bytes)`.
type DhSays = Arc<Mutex<Vec<(i32, Vec<u8>)>>>;

/// The sink every rig's scripts hand their notes to. The pin's harness keeps one
/// list per harness and reads it at the settle; this one is shared, because the
/// worn sections' drive thread and the comparing thread read the same order.
fn dh_sink(what: &str) -> (DhSays, RegionSink) {
    let log: DhSays = Arc::new(Mutex::new(Vec::new()));
    let sink = dh_sink_on(&log, what);
    (log, sink)
}

/// A sink handing every note to `log`, as the pin's harness keeps one list per
/// harness and reads it at the settle.
///
/// Two scripts started on one frame share one log by taking two sinks over the
/// same [`DhSays`] `Arc`, and the lines arrive in the order the drives handed
/// them. The lane test whose handler and caller are different scripts needs it:
/// `RegionSink` is a `Box<dyn FnMut>`, so one start moves its own.
fn dh_sink_on(log: &DhSays, what: &str) -> RegionSink {
    let sink_log = Arc::clone(log);
    let what = what.to_owned();
    Box::new(move |note: RegionNote| match note {
        RegionNote::Says(says) => {
            let mut log = sink_log.lock().unwrap_or_else(|error| error.into_inner());
            for say in says {
                log.push((say.channel, say.message));
            }
        }
        // The event trace rides the same sink and is not a say. A fault or a
        // kill closes the session, and a section whose session closed has not
        // run the handler its says came from, so both are failures here.
        RegionNote::Ran(_) => {}
        RegionNote::Fault(text) => panic!("the {what} drive faulted: {text}"),
        RegionNote::Killed { message } => panic!("the {what} session was killed: {message}"),
    })
}

/// The says the log holds from `from` on, as the compare takes them.
fn dh_takes(log: &DhSays, from: usize) -> Vec<(i32, Vec<u8>)> {
    let log = log.lock().unwrap_or_else(|error| error.into_inner());
    assert!(
        log.len() >= from,
        "the log holds {} lines and the compare reads from {from}",
        log.len()
    );
    log[from..].to_vec()
}

/// Compare a run's says with the recording's, line for line: the count, the
/// channel and the bytes are all the pin's.
fn dh_compare(what: &str, got: &[(i32, Vec<u8>)], want: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        want.len(),
        "the {what} section said {} lines, the pin recorded {}. Ferroan said [{}], the pin recorded [{}]",
        got.len(),
        want.len(),
        got.iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect::<Vec<_>>()
            .join(", "),
        want.iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect::<Vec<_>>()
            .join(", ")
    );
    // The two lines are bound under their own names: a pattern that reused
    // `want` and `got` would shadow the two slices with the pair's own fields
    // and compare a channel against a message.
    for (index, (recorded, said)) in want.iter().zip(got).enumerate() {
        assert_eq!(
            said.0, recorded.0,
            "the {what} says line {index} was on channel {}, the pin recorded {}",
            said.0, recorded.0
        );
        assert_eq!(
            &said.1,
            &recorded.1,
            "the {what} says line {index}: Ferroan said {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&said.1),
            String::from_utf8_lossy(&recorded.1)
        );
    }
}

// ── The frame rig ────────────────────────────────────────────────────────────

/// The region ini the frame opens on: the startup keys the pose replay's frame
/// carries, and no zone key — this row reads no clock.
fn dh_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// One stored part for the replay: a blank part with the given uuid, holding one
/// running LSL item when it names one. The item's asset type is the LSL text one
/// [`StoredScene::group_script_items`] filters on, which is what makes the worn
/// delivery find it and the frame's re-read of the start admit it.
fn dh_part(uuid: u128, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.scale = [1.0, 1.0, 1.0];
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// One group holding the given parts.
fn dh_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// A frame holding the given groups, as the pose replay's frame is built.
fn dh_frame(groups: Vec<ObjectGroup>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        dh_config(),
    )
    .expect("the frame opened")
}

/// Attach, log in and arrive, so the presence is a root the frame's own paths
/// treat as one, and hand back the viewer's feed. The copy of
/// `health_damage.rs`'s `rooted`, which lives in a sibling module and so is not
/// reachable from here.
fn dh_rooted(frame: &TerrainFrame, agent: Uuid, viewer_god: bool) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: if viewer_god {
            crate::GodController::new(crate::god_mode::GOD_LEVEL, false, true)
        } else {
            crate::GodController::default()
        },
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    seeds.store(true, Ordering::Release);
    frame.handshake_reply(agent, 0x7).unwrap();
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed
}

/// The frame's own script thread, as the drives reach it.
fn dh_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// Start one stored part's LSL item through the frame's region-start entry, the
/// entry the production region start runs, and hand back the thread whose
/// sessions the start held.
fn dh_start(
    frame: &TerrainFrame,
    part: u128,
    item: u128,
    source: &str,
    what: &str,
    sink: RegionSink,
) -> Arc<ScriptThread> {
    let request = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: Uuid::from_u128(part),
        asset_id: Uuid::nil(),
    };
    let outcome = frame
        .start_region_script(request, source.as_bytes(), true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    match outcome {
        RegionScriptOutcome::Started { finished, .. } => {
            assert!(finished, "the {what} start did not finish");
        }
        other => panic!("the {what} did not start: {other:?}"),
    }
    dh_thread(frame)
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn dh_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(DH_WAIT).expect("the frame did not answer")
}

/// A `SCENE_GET_HEALTH` call for one key, as the bridge carries the script's.
fn dh_health_call(part: u128, item: u128, text: &str) -> SceneCall {
    SceneCall {
        func: SCENE_GET_HEALTH,
        session: SessionId::Item(Uuid::from_u128(item)),
        owner: SceneOwner::Part(Uuid::from_u128(part)),
        item: None,
        args: SceneArgs {
            // The key rides as the bytes the bridge carries, which is what
            // `Scene::scene_get_health` reads through `from_utf8_lossy`.
            texts: vec![text.as_bytes().to_vec()],
            ..SceneArgs::default()
        },
    }
}

/// The float a `llGetHealth` answer carries, as the scene answered it.
fn dh_health_answer(answer: &SceneAnswer, what: &str) -> f32 {
    match answer {
        SceneAnswer::Value(SceneValue::Float(health)) => *health,
        other => panic!("the {what} answer is not a health float: {other:?}"),
    }
}

/// A `touch_start` post carrying one record, as `detected_pose_replay.rs`'s
/// `pose_touch_start` builds one and as the pin's `PostTouchEvent` posts it
/// (`PhloxEngine.cs` 1189-1190's `new object[] { 1 }`).
fn dh_touch_start() -> ObjectPost {
    ObjectPost {
        event: ObjectEvent::TouchStart,
        grab_update: false,
        pos: [0.0; 3],
        detect: DetectVars::one(DetectRecord::default()),
    }
}

/// Raise one touch at an item and drive it, the way the pin's
/// `SchedulerHarness.PostTouch(item)` raises one and the way
/// `detected_pose_replay.rs`'s `pose_post` plus `pose_pump` run one: the post
/// goes straight at the item through the script thread's public seam, and the
/// frozen clock delivers it. There is no scene-level touch entry yet — the
/// wiring that would raise one from the scene is a later row, as
/// `link_replay.rs` records — so this is the path, not a second one invented
/// here.
fn dh_touch(thread: &ScriptThread, item: u128, now: u64, what: &str) {
    thread
        .post_object(Uuid::from_u128(item), dh_touch_start())
        .unwrap_or_else(|error| panic!("the {what} touch post was refused: {error}"));
    let report = thread
        .set_region_clock(Some(now))
        .unwrap_or_else(|error| panic!("the {what} pump failed: {error}"));
    assert!(
        !report.capped,
        "the {what} drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread
            .session_state(Uuid::from_u128(item))
            .unwrap()
            .is_some(),
        "the {what} session is not held at {now}"
    );
}

/// The integer one recorded say carries, read out of its own bytes. The set's
/// reader casts every read to an integer before the string conversion —
/// `DamageHealth.cs`'s own reason for it, that no line of the recording depends
/// on either engine's float-to-text formatting — so the say is `<key> <integer>`
/// and the key is what tells the section's five apart.
fn dh_say_integer(say: &(i32, Vec<u8>), key: &str) -> i32 {
    let text = std::str::from_utf8(&say.1)
        .unwrap_or_else(|error| panic!("the recorded say is not UTF-8: {error}"));
    let value = text
        .strip_prefix(&format!("{key} "))
        .unwrap_or_else(|| panic!("the recorded say {text:?} is not a {key} read"));
    value
        .parse()
        .unwrap_or_else(|error| panic!("the {key} read is not a number: {text:?}: {error}"))
}

// ── The raw-scene rig ────────────────────────────────────────────────────────

/// A raw scene with one vulnerable presence at [`DH_TARGET_TEXT`]'s uuid and the
/// script thread `health_damage.rs`'s `damaged_scene` installs, `allow_damage`
/// set as the section records it. The worn prim and its seat are the caller's,
/// because no public `Request` wears one.
fn dh_worn_scene(groups: Vec<ObjectGroup>, allow_damage: bool) -> (Scene, Arc<ScriptThread>) {
    let mut scene = object_scene(groups, crate::culling::settings(true, true, 5000.0, 32.0));
    let mut avatar = Avatar::new(dh_target(), pose_at([0.0, 0.0, 22.0]), false, serials());
    // `ScenePresence.cs` 598: a presence starts invulnerable and the door's
    // guard at 5822 takes the batch, so only the false direction is used.
    avatar.health.set_invulnerable(false);
    scene.presences.insert(dh_target(), avatar);
    scene.allow_damage = allow_damage;
    let script = Arc::new(ScriptThread::start().expect("the script thread started"));
    // The drive's own context is what `llAdjustDamage` reads the running event's
    // handoff through, and the scripting side installs no context without a
    // bridge — `drive_context` answers `None` when either half is missing, and
    // the pin's `RunningEvent` is null where that happens, so the call shouts
    // inside a handler that is running one. The frame always installs its own; a
    // scene with no frame behind it installs this, and the four worn sections'
    // scripts make no scene call at all.
    script
        .set_scene_bridge(Arc::new(DhNoSceneCalls) as Arc<dyn SceneBridge>)
        .expect("the scene bridge installed");
    scene.script_clock.thread = Some(Arc::clone(&script));
    (scene, script)
}

/// The scene bridge a raw scene's script thread runs under. The frame installs
/// [`FrameBridge`], which routes every call to the frame thread; a scene with no
/// frame behind it has nowhere to route to, and the sections that run on one
/// wear a handler whose script says and adjusts. A call this bridge answers is a
/// script these sections do not run, so it is loud rather than quiet: the session
/// faults, and the sink hands the kill over as a note this replay panics on.
struct DhNoSceneCalls;

impl SceneBridge for DhNoSceneCalls {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        panic!(
            "a damage section's script made the scene call {}, which no worn handler in this recording makes",
            call.func
        )
    }
}

/// Seat one stored part on the presence, the way `AttachmentsModule.AttachToAgent`
/// wears one: `Scene::add_attachment` writes the group-side mark and the
/// presence-side list in one call (`ScenePresence.cs` 5858-5871), and the
/// presence-side list is the only thing the delivery's walk reads, which is what
/// `PhloxEngine.AttachmentScripts` (`PhloxEngine.cs` 1939-1956) enumerates.
fn dh_seat(scene: &Scene, part: u128, point: u8) -> u32 {
    let local = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(part))
        .unwrap_or_else(|| panic!("no live part carries {part:#x}"));
    scene
        .add_attachment(dh_target(), local, point)
        .expect("the presence holds and the group is stored");
    local
}

/// Start one worn part's LSL item on the scene's own script thread, directly:
/// the thread's own region start, which is what the frame's request runs and
/// what a scene with no frame behind it has to reach for.
fn dh_worn_start(
    thread: &ScriptThread,
    part: u128,
    item: u128,
    source: &str,
    what: &str,
    sink: RegionSink,
) {
    let routing = StartRouting {
        object: Uuid::from_u128(part),
        flags: 0,
        layout: shipped_layout(),
    };
    let start = thread
        .region_start(
            Uuid::from_u128(item),
            Uuid::nil(),
            source.as_bytes(),
            // The region start's own arrival, so the session is held exactly as
            // the frame's request would hold it. The worn handlers carry no
            // `changed()`, so the arrival posts nothing either way and the
            // recording carries no changed line for these sections.
            REGION_START_ARRIVAL.change,
            true,
            sink,
            routing,
            None,
        )
        .unwrap_or_else(|error| panic!("the {what} start was refused: {error}"));
    assert!(
        start.queued_state_entry,
        "the {what} start queued no state_entry"
    );
}

/// Drive the script thread on a second thread while `call` runs, the shape the
/// pin's harness has.
///
/// `ApplyDamage` posts `on_damage` to the script thread and then blocks in the
/// bound `PhloxEngine.cs` 1888 runs — `crate::health::wait_for_damage_handlers` — for the posted
/// handler to answer, and a handler only runs on a drive. So one thread drives
/// while the caller makes the call: the scheduler runs the handler while the
/// door waits, exactly as the pin's does, and the adjustment lands before the
/// amounts do.
fn dh_drive<T>(thread: &Arc<ScriptThread>, call: impl FnOnce() -> T) -> T {
    let stop = Arc::new(AtomicBool::new(false));
    let clock = Arc::new(AtomicU64::new(DH_BASE_MS));
    let driver = {
        let thread = Arc::clone(thread);
        let stop = Arc::clone(&stop);
        let clock = Arc::clone(&clock);
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_millis(4_000);
            while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                let now = clock.fetch_add(25, Ordering::Relaxed);
                let _ = thread.set_region_clock(Some(now));
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    let out = call();
    stop.store(true, Ordering::Release);
    let _ = driver.join();
    // One last drive on this thread, past every reading the driver froze at, so
    // a post the door made after its wait ended — `final_damage` is posted after
    // the amounts land (`PhloxEngine.cs` 1906) — is delivered before the says
    // are read.
    let now = clock.fetch_add(25, Ordering::Relaxed) + 1_000;
    let report = thread
        .set_region_clock(Some(now))
        .expect("the settling drive ran");
    assert!(
        !report.capped,
        "the settling drive hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    out
}

/// The lane worker's two steps on a raw scene (Q474): bound the posted handlers
/// through the production wait, then land the batch. This is
/// `scene_damage_health::damage_waited` with the second request replaced by the
/// call it reaches, because a raw [`Scene`] has no frame to send it to.
///
/// A call the door refused — a gate, the guard, an empty batch — or one that
/// owed no wait and landed on the frame has already landed, and `None` is that
/// answer. The four worn sections drive the two scene bodies directly and are
/// the frame half of the lane path, so this is the worker half they need beside
/// them; the lane tests below reach both halves over the real requests.
fn dh_wait_and_land(scene: &mut Scene, wait: Option<DamageWait>) {
    let Some(wait) = wait else {
        return;
    };
    wait.wait_for_handlers();
    scene.land_damage_worn(wait);
}

/// The presence's own health, read off the raw scene's door.
fn dh_presence_health(scene: &Scene) -> f32 {
    scene.presences[&dh_target()].health.health()
}

/// The run state a held session reads, as the pin spells it (`RunState.name`,
/// the pin's `RunState.Waiting`).
fn dh_runstate(thread: &ScriptThread, item: u128, what: &str) -> String {
    thread
        .session_state(Uuid::from_u128(item))
        .unwrap_or_else(|error| panic!("the {what} session could not be read: {error}"))
        .map(|state| state.runstate.name().to_owned())
        .unwrap_or_else(|| panic!("the {what} session is not held"))
}

/// The target uuid the set's own LSL text names.
fn dh_target() -> Uuid {
    Uuid::parse_str(DH_TARGET_TEXT).expect("the recording's target key parses")
}

/// The presence's health, read back through the frame's own scene-call door.
///
/// This is deliberately NOT the path the call under test took. A lane's
/// `llSetHealth` reached the scene over `Request::LlSetHealth`; what is read
/// here crosses the frame's request channel as `SCENE_GET_HEALTH` and is answered
/// by [`Scene::scene_get_health`], so the witness and the thing witnessed are
/// two paths and a wire that carried a wrong value cannot answer for itself.
///
/// The read needs no worn prim and no gate: `llGetHealth` carries neither, and
/// the presence it reads is a root agent, so the answer is the health and not
/// the `-1` the child branch gives.
fn dh_health_through(frame: &TerrainFrame, part: u128, item: u128, what: &str) -> f32 {
    dh_health_answer(
        &dh_call(frame, dh_health_call(part, item, DH_TARGET_TEXT)),
        what,
    )
}

/// Seat one stored part on the presence through the frame's own door (Q474),
/// the frame rig's [`dh_seat`].
///
/// It needs a `Request` of its own because no production one wears a prim:
/// `Scene::add_attachment` is the only writer of a presence's attachment list,
/// it is not reachable from outside `crate::frame`, and a live frame therefore
/// has no door to a worn delivery. `Request::Wear` is that door, test-only, and
/// it writes both halves in one call as `AttachmentsModule.AttachToAgent` does
/// (`ScenePresence.cs` 5858-5871).
fn dh_wear(frame: &TerrainFrame, part: u128, point: u8) {
    let (reply, seated) = mpsc::channel();
    frame
        .request(Request::Wear {
            agent: dh_target(),
            part: Uuid::from_u128(part),
            point,
            reply,
        })
        .expect("the frame is running");
    let seated = seated
        .recv_timeout(DH_WAIT)
        .expect("the frame did not answer the seat");
    assert!(
        seated,
        "the seat of {part:#x} was refused: the scene holds no such part, or no presence to seat it on"
    );
}

/// Wait for the door's own announcement to reach the viewer's feed, and hand
/// back every health packet it holds.
///
/// The announcement is the exact witness of a landing and a read of the presence
/// is not, for a reason that is the pin's own: the heal tick
/// (`ScenePresence.cs` 1344-1358, held at `health.rs` 422-443) adds
/// `heal_rate * frame_time` — 0.5 × 0.0909, so 0.04545 — on every frame after the
/// health leaves the default, and the frame loop runs on its own thread while
/// this test waits. The door writes its announcement at the landing, before any
/// tick, so the packet holds the value the script's literal named and a later
/// read of the presence does not.
///
/// No frame is raised here. The loop is the frame's own, and `wait_frames` would
/// only add ticks to the health a later read sees.
fn dh_await_sent(feed: &ViewerFeed, what: &str) -> Vec<f32> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let held = dh_health_packets(feed);
        if !held.is_empty() {
            return held;
        }
        if Instant::now() >= deadline {
            panic!(
                "the {what} call never announced a health to the viewer after ten seconds of \
                 the frame's own loop"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A fixed window in which nothing is expected to happen, as the recording's own
/// `damage-disabled` case takes one: longer than the frame's period and than the
/// door's bound wait, so a request that had been made would have landed inside
/// it. A window that proves nothing happened is the only honest form of that
/// claim, and its length is the claim's whole witness.
fn dh_window(frame: &TerrainFrame, millis: u64) {
    let deadline = Instant::now() + Duration::from_millis(millis);
    while Instant::now() < deadline {
        wait_frames(frame, 1);
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ── The ten sections ─────────────────────────────────────────────────────────

/// The `scene` section: the three defaults the sections below turn. The region's
/// flag is read through the frame's own door, the one the region's stored-row
/// install writes through; the presence's two are read off a fresh
/// [`AvatarHealth`], which is what `SceneHelpers.AddScenePresence` makes one and
/// what no login in this row changes.
#[test]
fn the_scene_section_records_the_defaults_the_other_sections_turn() {
    let recording = dh_recording();
    let section = recording.section("scene");
    assert_eq!(
        section.allow_damage,
        Some(false),
        "the scene section's gate"
    );
    assert_eq!(section.health.len(), 1, "the scene section's health lines");
    assert_eq!(
        section.invulnerable,
        Some(true),
        "the scene section's invulnerable line"
    );
    assert!(
        section.says.is_empty(),
        "the scene section said {:?}, and the pin's harness requires a fresh presence to have sent no health",
        section.say_texts()
    );

    // `RegionSettings.cs` 148 defaults `AllowDamage` false, and the scene starts
    // false until the region installs the stored row.
    let frame = dh_frame(vec![]);
    assert!(
        !frame.allow_damage(None).unwrap().blocking_wait().unwrap(),
        "the frame's region enables damage, and the recording's scene section says it does not"
    );

    // `ScenePresence.cs` 598: `Invulnerable` defaults true, and its setter heals
    // to 100 when set true, so a fresh presence is at the default health and
    // invulnerable. The two are read off the presence a worn scene seats, so the
    // defaults compared are the ones the damage sections run against.
    let (scene, _script) = dh_worn_scene(vec![], false);
    assert!(
        !scene.allow_damage,
        "the raw scene enables damage, and the recording's scene section says it does not"
    );
    let fresh = Avatar::new(dh_target(), pose_at([0.0, 0.0, 22.0]), false, serials());
    assert_eq!(
        fresh.health.health(),
        section.health[0],
        "a fresh presence's health is not the recorded one"
    );
    assert_eq!(
        fresh.health.health(),
        HEALTH_DEFAULT,
        "the recorded default health is not the door's own constant"
    );
    assert_eq!(
        fresh.health.invulnerable(),
        section.invulnerable.unwrap(),
        "a fresh presence's invulnerability is not the recorded one"
    );
    // The same two off the seated presence, and off the scene's own flag.
    assert_eq!(
        dh_presence_health(&scene),
        section.health[0],
        "the presence the worn sections damage is not at the recorded default"
    );
}

/// The `set-damage` section: `llSetDamage(40.0)` from the child of a two-part
/// linkset. The script runs through the frame's region start and its call
/// reaches the scene through the bridge, so what is compared is the bridge's own
/// path — `SCENE_SET_DAMAGE` into [`Scene::scene_set_damage`], the host resolved
/// through `scene_owner_local`, and the write landing on the ROOT
/// (`SceneObjectGroup.cs` 2069-2074) — read back through `part_damage`, the only
/// production-shaped readback this row has.
#[test]
fn the_set_damage_section_writes_the_root_of_the_linkset() {
    let recording = dh_recording();
    let section = recording.section("set-damage");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("link-child")],
        "the set-damage section is not the recording of damage-health-link-child.lsl"
    );
    assert_eq!(section.says.len(), 1, "the set-damage section's say count");

    let frame = dh_frame(vec![dh_group(vec![
        dh_part(DH_LINK_ROOT, None),
        dh_part(DH_LINK_CHILD, Some(DH_ITEM)),
    ])]);
    let (log, sink) = dh_sink("set-damage");
    let thread = dh_start(
        &frame,
        DH_LINK_CHILD,
        DH_ITEM,
        dh_lsl("link-child"),
        "set-damage",
        sink,
    );
    let report = thread
        .set_region_clock(Some(DH_BASE_MS))
        .expect("the set-damage pump ran");
    assert!(!report.capped, "the set-damage drain hit a cap");

    dh_compare("set-damage", &dh_takes(&log, 0), &section.says);

    let root = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DH_LINK_ROOT))
        .expect("no live part carries the linkset's root");
    let child = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DH_LINK_CHILD))
        .expect("no live part carries the linkset's child");
    assert_ne!(
        root, child,
        "the linkset's two parts share a local id, and the recording's harness requires them apart"
    );

    let written = frame
        .objects
        .part_damage(root)
        .unwrap_or_else(|| panic!("the root's damage cannot be read back"));
    assert_eq!(
        written,
        section
            .damage("root-damage")
            .expect("the section records the root's damage"),
        "llSetDamage from the child did not land the recorded value on the root"
    );
    assert_eq!(
        written, 40.0,
        "the recorded root damage is not the value the script writes"
    );
    // The child's own `m_damage` stays -1.0 (`SceneObjectPart.cs` 359) because
    // the write resolves to the root and lands there alone. Ferroan stores no
    // per-part damage, so what is comparable is the resolution: a child id reads
    // the same root the pin's group property does.
    assert_eq!(
        frame.objects.part_damage(child),
        Some(written),
        "the child does not resolve to the root, so the write could not have landed where the pin's group property puts it"
    );
    assert_eq!(
        section.damage("group-damage"),
        section.damage("root-damage"),
        "the recording's group damage is not the root damage, and SceneObjectGroup.Damage is m_rootPart.Damage"
    );
}

/// The `set-damage-clamp-low` section: `llSetDamage(-5.0)` lands 0.0, the low
/// end of `Math.Clamp(damage, 0f, 100f)` (`LSLSystemAPI.cs` 6712).
#[test]
fn the_clamp_low_section_clamps_to_the_low_end() {
    let recording = dh_recording();
    let section = recording.section("set-damage-clamp-low");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("clamp-low")],
        "the clamp-low section is not the recording of damage-health-clamp-low.lsl"
    );

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_CLAMP_LOW_PART,
        Some(DH_CLAMP_LOW_ITEM),
    )])]);
    let (log, sink) = dh_sink("clamp-low");
    let thread = dh_start(
        &frame,
        DH_CLAMP_LOW_PART,
        DH_CLAMP_LOW_ITEM,
        dh_lsl("clamp-low"),
        "clamp-low",
        sink,
    );
    let report = thread
        .set_region_clock(Some(DH_BASE_MS))
        .expect("the clamp-low pump ran");
    assert!(!report.capped, "the clamp-low drain hit a cap");

    dh_compare("clamp-low", &dh_takes(&log, 0), &section.says);
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DH_CLAMP_LOW_PART))
        .expect("no live part carries the clamp-low prim");
    assert_eq!(
        frame.objects.part_damage(local),
        section.damage("root-damage"),
        "llSetDamage(-5.0) did not clamp to the recorded value"
    );
    assert_eq!(
        section.damage("root-damage"),
        Some(0.0),
        "the recording's clamp-low value is not zero"
    );
}

/// The `set-damage-clamp-high` section: `llSetDamage(250.0)` lands 100.0, the
/// high end of the same clamp.
#[test]
fn the_clamp_high_section_clamps_to_the_high_end() {
    let recording = dh_recording();
    let section = recording.section("set-damage-clamp-high");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("clamp-high")],
        "the clamp-high section is not the recording of damage-health-clamp-high.lsl"
    );

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_CLAMP_HIGH_PART,
        Some(DH_CLAMP_HIGH_ITEM),
    )])]);
    let (log, sink) = dh_sink("clamp-high");
    let thread = dh_start(
        &frame,
        DH_CLAMP_HIGH_PART,
        DH_CLAMP_HIGH_ITEM,
        dh_lsl("clamp-high"),
        "clamp-high",
        sink,
    );
    let report = thread
        .set_region_clock(Some(DH_BASE_MS))
        .expect("the clamp-high pump ran");
    assert!(!report.capped, "the clamp-high drain hit a cap");

    dh_compare("clamp-high", &dh_takes(&log, 0), &section.says);
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DH_CLAMP_HIGH_PART))
        .expect("no live part carries the clamp-high prim");
    assert_eq!(
        frame.objects.part_damage(local),
        section.damage("root-damage"),
        "llSetDamage(250.0) did not clamp to the recorded value"
    );
    // The ceiling is the pin's own literal, `Math.Clamp(value, 0f, 100f)` at
    // `LSLSystemAPI.cs` 6712, and not a fresh presence's default health: the
    // two are different facts that happen to carry the same number, so this
    // compares the recorded line against 100.0 written out rather than against
    // the constant the scene's clamp is bound to.
    assert_eq!(
        section.damage("root-damage"),
        Some(100.0),
        "the recording's clamp-high value is not the pin's clamp ceiling of 100.0"
    );
}

/// The `get-health` section: the three answers and the two that are not, and the
/// child-agent turn. The reader runs through the frame's region-start entry, as
/// `set-damage` and `adjust-outside` do, so its five say lines are compared byte
/// for byte — the count, the channel and the bytes are all the pin's.
///
/// Every one of the five is a rendering of one `llGetHealth` read, so the same
/// five reads are also answered directly through `SCENE_GET_HEALTH` on the
/// frame's request channel and compared as the values the script's own
/// `(integer)` cast produced. The two compares are not redundancy: the say lines
/// are what the pin recorded and what a reader that answered the wrong key, or
/// read the wrong presence, or skipped the child test, would get wrong, and the
/// value compares are what name the property a wrong answer breaks — the say
/// lines say `"bad -1"` and the value compare says the refusal is `-1` and not
/// `0`. Both are kept, and the mutation battery for this section runs against
/// each.
///
/// What is compared is [`Scene::scene_get_health`] against the pin's
/// `llGetHealth` (`LSLSystemAPI.cs` 20124-20132), on a region whose `AllowDamage`
/// is false, which the read carries no gate for.
///
/// The two touches are raised the way the pin's harness raises them
/// (`SchedulerHarness.PostTouch(item)` posts a `TOUCH_START` straight at the
/// item) and the way `detected_pose_replay.rs` posts one: `ScriptThread::
/// post_object` with an `ObjectEvent::TouchStart` post carrying one detect
/// record, then a drive on the frozen clock. There is no scene-level touch entry
/// yet — the wiring that would raise one from the scene is a later row, as
/// `link_replay.rs` records — so the post goes at the item and not at the part,
/// and this test invents no second path.
#[test]
fn the_get_health_section_answers_the_three_and_the_child_turn() {
    let recording = dh_recording();
    let section = recording.section("get-health");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("reader")],
        "the get-health section is not the recording of damage-health-reader.lsl"
    );
    assert_eq!(
        section.allow_damage, None,
        "the get-health section records no gate, as the pin's harness does not turn one"
    );
    // The entry's three reads, then the two touches: the child agent's -1 and
    // the root agent's own health. The compare slices this list, so the count is
    // pinned here rather than left to a range panic.
    assert_eq!(
        section.says.len(),
        5,
        "the get-health section recorded {} says, not the entry's three and the two touches",
        section.says.len()
    );
    assert_eq!(
        section.health.len(),
        1,
        "the get-health section's health witnesses"
    );

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_READER_PART,
        Some(DH_READER_ITEM),
    )])]);
    let feed = dh_rooted(&frame, dh_target(), false);
    frame
        .set_invulnerable(dh_target(), false)
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (log, sink) = dh_sink("get-health");
    let thread = dh_start(
        &frame,
        DH_READER_PART,
        DH_READER_ITEM,
        dh_lsl("reader"),
        "get-health",
        sink,
    );

    // One read, on the frame's own request channel, as the bridge carries it.
    let answer = |text: &str| {
        dh_health_answer(
            &dh_call(&frame, dh_health_call(DH_READER_PART, DH_READER_ITEM, text)),
            "get-health",
        )
    };

    // The entry's three reads: a present root agent, a key the engine's parser
    // refuses, and an absent presence. The say lines first, then the same three
    // answered directly.
    let report = thread
        .set_region_clock(Some(DH_BASE_MS))
        .expect("the reader's entry pump ran");
    assert!(
        !report.capped,
        "the reader's entry drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    dh_compare(
        "get-health entry (target, bad, absent)",
        &dh_takes(&log, 0),
        &section.says[..3],
    );
    assert_eq!(
        answer(DH_TARGET_TEXT) as i32,
        dh_say_integer(&section.says[0], "target"),
        "the present root agent's read is not what the pin recorded"
    );
    assert_eq!(
        answer("not-a-key") as i32,
        dh_say_integer(&section.says[1], "bad"),
        "the key the parser refuses is not answered -1"
    );
    assert_eq!(
        answer(DH_ABSENT_TEXT) as i32,
        dh_say_integer(&section.says[2], "absent"),
        "the absent presence is not answered -1"
    );
    assert_eq!(
        dh_say_integer(&section.says[1], "bad"),
        -1,
        "the recording's refusal is not -1, so the compare above proves nothing"
    );

    // The same presence as a child agent answers -1 whatever its health is
    // (`LSLSystemAPI.cs` 20129's `IsChildAgent`, `ScenePresence.cs` 1001), and
    // the touch the pin raises between the two turns says so.
    frame
        .make_child(dh_target())
        .unwrap()
        .blocking_wait()
        .unwrap();
    dh_touch(&thread, DH_READER_ITEM, DH_BASE_MS + 100, "the child agent");
    dh_compare(
        "get-health touch as a child agent",
        &dh_takes(&log, 3),
        &section.says[3..4],
    );
    assert_eq!(
        answer(DH_TARGET_TEXT) as i32,
        dh_say_integer(&section.says[3], "touch"),
        "the child agent is not answered -1"
    );
    assert_eq!(
        dh_say_integer(&section.says[3], "touch"),
        -1,
        "the recording's child-agent read is not -1, so the compare above proves nothing"
    );

    // And its own health once it is a root agent again — the section's `health`
    // witness, off the same read, and the touch that says it.
    frame.set_child(dh_target(), false).unwrap();
    wait_frames(&frame, 2);
    dh_touch(&thread, DH_READER_ITEM, DH_BASE_MS + 200, "the root agent");
    dh_compare(
        "get-health touch as a root agent",
        &dh_takes(&log, 4),
        &section.says[4..5],
    );
    assert_eq!(
        answer(DH_TARGET_TEXT),
        section.health[0],
        "the presence is not answered its own health once it is a root agent again"
    );
    assert_eq!(
        answer(DH_TARGET_TEXT) as i32,
        dh_say_integer(&section.says[4], "touch"),
        "the root agent's read is not what the pin recorded"
    );

    // `Require(client.Sent.Count == 0, "llGetHealth sent a health")`: the read
    // tells the viewer nothing. The health is at the default, so the heal tick's
    // own change from `lastHealthSent` is zero and nothing is sent either way.
    wait_frames(&frame, 2);
    let sent = dh_health_packets(&feed);
    assert!(sent.is_empty(), "llGetHealth sent a health: {sent:?}");
}

/// The `HealthMessage` values the viewer's feed holds, in queue order, as
/// `health_damage.rs` reads them.
fn dh_health_packets(feed: &ViewerFeed) -> Vec<f32> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Health(health) => Some(health),
            _ => None,
        })
        .collect()
}

/// The `damage-enabled` section: `llDamage(target, 10.0, 0)` from a plain prim
/// against an adjusting `on_damage` on the worn attachment. 4.0 lands, so the
/// health is 96.0, and `final_damage` follows the adjusted amount.
///
/// The call is [`Scene::ll_damage`] driven directly, which is the frame half of
/// the lane body the script thread's factory reaches through
/// `Request::LlDamage`; the worn handler runs on the scene's own script thread
/// and its says are the recording's.
#[test]
fn the_damage_enabled_section_lands_the_adjusted_amount() {
    let recording = dh_recording();
    let section = recording.section("damage-enabled");
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("hud"), dh_script_hash("damager")],
        "the damage-enabled section is not the recording of damage-health-hud.lsl \
         and damage-health-damager.lsl, in the order the section rez's them"
    );

    let (mut scene, script) = dh_worn_scene(
        vec![
            dh_group(vec![dh_part(DH_HUD_PART, Some(DH_HUD_ITEM))]),
            // The caller's own prim: a plain prim in the scene, worn by nobody,
            // whose local id the entry carries. `llDamage` resolves it before it
            // touches the world (`LSLSystemAPI.cs` 21737's host).
            dh_group(vec![dh_part(DH_DAMAGER_PART, None)]),
        ],
        true,
    );
    let (log, sink) = dh_sink("damage-enabled");
    dh_worn_start(
        &script,
        DH_HUD_PART,
        DH_HUD_ITEM,
        dh_lsl("hud"),
        "damage-enabled",
        sink,
    );
    // The seat, and the walk's own source: the root the presence wears and the
    // LSL item ids `PhloxEngine.AttachmentScripts` (`PhloxEngine.cs` 1939-1956)
    // enumerates off it. The delivery reads the same two, so a seat that wrote
    // only one half, or a stored row the LSL-text filter skips, posts nothing and
    // the section's says and health go red. `Scene::worn_script_items` itself is
    // private to its own module and not reachable from here, so the two facts it
    // is built from are what is asserted.
    let hud = dh_seat(&scene, DH_HUD_PART, 1);
    assert_eq!(
        scene.attachments_count(dh_target()),
        1,
        "the presence wears more than the one hud this section's handler answers"
    );
    assert_eq!(
        scene.objects.group_script_items(hud),
        vec![Uuid::from_u128(DH_HUD_ITEM)],
        "the worn root's script items are not the hud's, so the delivery's walk resolves nothing"
    );

    let caller = std::thread::current().id();
    dh_drive(&script, || {
        let wait = scene.ll_damage(
            (Uuid::from_u128(DH_DAMAGER_PART), Uuid::from_u128(DH_OWNER)),
            dh_target(),
            10.0,
            0,
            caller,
        );
        dh_wait_and_land(&mut scene, wait);
    });

    dh_compare("damage-enabled", &dh_takes(&log, 0), &section.says);
    assert_eq!(
        dh_presence_health(&scene),
        section.health[0],
        "the adjusted amount did not land: the worn handler's 4.0 is what the door lands"
    );
    assert_eq!(
        section.health[0], 96.0,
        "the recorded health is not 100 minus the adjusted 4.0"
    );
    assert_eq!(
        dh_runstate(&script, DH_HUD_ITEM, "damage-enabled"),
        RunState::Waiting.name(),
        "the worn handler did not come back to Waiting after the door ran"
    );
}

/// The `set-health` section: the absolute form twice. 50.0 from 100.0 is a
/// damage of 50.0 and 75.0 from 50.0 is a damage of -25.0, which heals —
/// `LSLSystemAPI.cs` 20170 turns the health it is given into
/// `sp.Health - health` and hands that to `ApplyDamage`. No worn script here, so
/// nothing is posted and the two calls are [`Scene::ll_set_health`] driven
/// directly.
#[test]
fn the_set_health_section_lowers_then_heals() {
    let recording = dh_recording();
    let section = recording.section("set-health");
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("healer-50"), dh_script_hash("healer-75")],
        "the set-health section is not the recording of the two healer sources"
    );
    assert_eq!(
        section.health.len(),
        2,
        "the section's two health witnesses"
    );
    assert_eq!(section.runstate.len(), 2, "the section's two run states");

    // No script thread is driven here: the section wears nothing, so the door
    // posts nothing and waits for nothing, and the two calls are the whole of it.
    let (mut scene, _script) = dh_worn_scene(
        vec![
            dh_group(vec![dh_part(DH_HEALER_PART, Some(DH_HEALER_ITEM))]),
            dh_group(vec![dh_part(DH_HEALER2_PART, Some(DH_HEALER2_ITEM))]),
        ],
        true,
    );
    assert_eq!(
        scene.attachments_count(dh_target()),
        0,
        "the presence wears something, and the section exists to land a difference no handler rewrites"
    );

    let caller = std::thread::current().id();
    let first = (Uuid::from_u128(DH_HEALER_PART), Uuid::from_u128(DH_OWNER));
    let second = (Uuid::from_u128(DH_HEALER2_PART), Uuid::from_u128(DH_OWNER));
    let first_wait = scene.ll_set_health(first, dh_target(), 50.0, caller);
    dh_wait_and_land(&mut scene, first_wait);
    assert_eq!(
        dh_presence_health(&scene),
        section.health[0],
        "the first llSetHealth did not land the recorded health"
    );
    assert_eq!(
        section.health[0], 50.0,
        "the recorded health after the first call is not 50"
    );
    let second_wait = scene.ll_set_health(second, dh_target(), 75.0, caller);
    dh_wait_and_land(&mut scene, second_wait);
    assert_eq!(
        dh_presence_health(&scene),
        section.health[1],
        "the second llSetHealth did not heal the presence to the recorded health"
    );
    assert_eq!(
        section.health[1], 75.0,
        "the recorded health after the second call is not 75"
    );
    // A heal is a negative amount through the same door, and the door clamps
    // above 100 rather than past it: 75 is not the clamp's answer, so the second
    // call could only have healed.
    assert!(
        section.health[1] < HEALTH_DEFAULT,
        "the healed health reached the default, so the second call could not have healed"
    );
}

/// The `damage-disabled` section: `AllowDamage` false, the call is a silent
/// no-op (`LSLSystemAPI.cs` 21741), so the worn script says nothing, the health
/// does not move and no health is sent. Proven with a window that runs the
/// handler had the gate let the call through, never with a wait on a negative.
#[test]
fn the_damage_disabled_section_is_a_silent_no_op() {
    let recording = dh_recording();
    let section = recording.section("damage-disabled");
    assert_eq!(section.allow_damage, Some(false), "the section's gate");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("hud"), dh_script_hash("damager")],
        "the damage-disabled section is not the recording of the same two sources \
         the enabled one runs, which is what makes the refusal the section's only \
         difference"
    );
    assert_eq!(
        section.said_count,
        Some(0),
        "the section's said-count is not zero"
    );
    assert!(
        section.says.is_empty(),
        "the section recorded {:?} says beside its said-count of {}",
        section.say_texts(),
        section.said_count.unwrap_or(usize::MAX)
    );

    let (mut scene, script) = dh_worn_scene(
        vec![
            dh_group(vec![dh_part(DH_HUD_PART, Some(DH_HUD_ITEM))]),
            dh_group(vec![dh_part(DH_DAMAGER_PART, None)]),
        ],
        false,
    );
    let (log, sink) = dh_sink("damage-disabled");
    dh_worn_start(
        &script,
        DH_HUD_PART,
        DH_HUD_ITEM,
        dh_lsl("hud"),
        "damage-disabled",
        sink,
    );
    dh_seat(&scene, DH_HUD_PART, 1);
    assert!(
        !scene.allow_damage,
        "the scene enables damage, and the section exists to show the call never reaches the door"
    );

    let caller = std::thread::current().id();
    dh_drive(&script, || {
        let wait = scene.ll_damage(
            (Uuid::from_u128(DH_DAMAGER_PART), Uuid::from_u128(DH_OWNER)),
            dh_target(),
            10.0,
            0,
            caller,
        );
        dh_wait_and_land(&mut scene, wait);
    });

    assert!(
        dh_takes(&log, 0).is_empty(),
        "the refused call still ran the worn handler, and the pin recorded said-count {}",
        section.said_count.unwrap_or(usize::MAX)
    );
    assert_eq!(
        dh_presence_health(&scene),
        section.health[0],
        "the refused call moved the health"
    );
    assert_eq!(
        section.health[0], HEALTH_DEFAULT,
        "the recorded health is not the default the presence starts at"
    );
    assert_eq!(
        section.send_count,
        Some(0),
        "the refused call sent a health"
    );
}

/// The child-agent gate both lane bodies carry ahead of `AllowDamage`. The pin
/// returns before it touches the world when the target presence is a child
/// agent: `llDamage` at `LSLSystemAPI.cs` 21740 and `llSetHealth` at 20162 both
/// run `if (sp == null || sp.IsChildAgent) return;`, reading
/// `ScenePresence.cs` 1001's `IsChildAgent`. [`Scene::ll_damage`] and
/// [`Scene::ll_set_health`] mirror it with their `if child { return None; }`,
/// ahead of the `allow_damage` test the `damage-disabled` section proves. The
/// recording has no child-agent damage or health section — the pin's harness
/// never made the target one for this set — so this is the frame-side proof the
/// gate holds where `damage-enabled` and `set-health` prove it opens: the same
/// worn `on_damage` handler the enabled section runs, seated as that section
/// seats it, with the target made a child instead of `AllowDamage` turned off.
/// Mutating either gate to fall through posts the batch to this handler, which
/// says and moves the health off the default, reddening the compares below.
#[test]
fn the_child_agent_gate_is_a_silent_no_op_for_ll_damage_and_ll_set_health() {
    let (mut scene, script) = dh_worn_scene(
        vec![
            dh_group(vec![dh_part(DH_HUD_PART, Some(DH_HUD_ITEM))]),
            dh_group(vec![dh_part(DH_DAMAGER_PART, None)]),
        ],
        true,
    );
    let (log, sink) = dh_sink("child-agent");
    dh_worn_start(
        &script,
        DH_HUD_PART,
        DH_HUD_ITEM,
        dh_lsl("hud"),
        "child-agent",
        sink,
    );
    dh_seat(&scene, DH_HUD_PART, 1);
    assert!(
        scene.allow_damage,
        "the gate under test is the child one, so the region must enable damage"
    );
    assert_eq!(
        dh_presence_health(&scene),
        HEALTH_DEFAULT,
        "the presence does not start at the default health a no-op must leave it at"
    );

    // Make the target a child agent the way `MakeChildAgent` does
    // (`ScenePresence.cs` 1185 sets `IsChildAgent = true`), and assert the
    // gate's own input is set, so a body that stopped reading `child_agent()`
    // could not pass on a presence that was never a child.
    scene
        .presences
        .get_mut(&dh_target())
        .expect("the target presence")
        .body
        .set_child(true);
    assert!(
        scene.presences[&dh_target()].body.child_agent(),
        "the target is not a child agent, so the gate below is not exercised"
    );

    let caller = std::thread::current().id();
    let (damage_refused, health_refused) = dh_drive(&script, || {
        let damage = scene.ll_damage(
            (Uuid::from_u128(DH_DAMAGER_PART), Uuid::from_u128(DH_OWNER)),
            dh_target(),
            10.0,
            0,
            caller,
        );
        let health = scene.ll_set_health(
            (Uuid::from_u128(DH_DAMAGER_PART), Uuid::from_u128(DH_OWNER)),
            dh_target(),
            50.0,
            caller,
        );
        // The child gate answers `None` for both: nothing is raised, so no wait
        // is owed and there is no batch to land.
        let refused = (damage.is_none(), health.is_none());
        dh_wait_and_land(&mut scene, damage);
        dh_wait_and_land(&mut scene, health);
        refused
    });
    assert!(
        damage_refused,
        "llDamage raised damage through the door at a child agent"
    );
    assert!(
        health_refused,
        "llSetHealth raised damage through the door at a child agent"
    );
    assert!(
        dh_takes(&log, 0).is_empty(),
        "the refused call still ran the worn on_damage handler"
    );
    assert_eq!(
        dh_presence_health(&scene),
        HEALTH_DEFAULT,
        "the child-agent call moved the presence's health off the default"
    );
}

/// The `adjust-outside` section: `llAdjustDamage` at `state_entry`, where
/// `RunningEvent` is null and the call shouts `ShoutError` on `DEBUG_CHANNEL`
/// (`LSLSystemAPI.cs` 20146-20150, `SlConst.cs` 77), and the synchronous shim
/// (`SyscallShim.cs` 6812-6818) means the script's own next line runs after it.
/// The shout's bytes are the pin's and are compared byte for byte.
#[test]
fn the_adjust_outside_section_shouts_and_carries_on() {
    let recording = dh_recording();
    let section = recording.section("adjust-outside");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("shouter")],
        "the adjust-outside section is not the recording of damage-health-shouter.lsl"
    );
    assert_eq!(section.says.len(), 2, "the section's two says");
    assert_eq!(
        section.says[0].0, DEBUG_CHANNEL,
        "the section's first say is not on the debug channel, so it is not the shout"
    );
    assert_eq!(
        section.says[1].0, 0,
        "the section's second say is not on channel 0"
    );

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_SHOUTER_PART,
        Some(DH_SHOUTER_ITEM),
    )])]);
    let _feed = dh_rooted(&frame, dh_target(), false);
    let (log, sink) = dh_sink("adjust-outside");
    let thread = dh_start(
        &frame,
        DH_SHOUTER_PART,
        DH_SHOUTER_ITEM,
        dh_lsl("shouter"),
        "adjust-outside",
        sink,
    );
    let report = thread
        .set_region_clock(Some(DH_BASE_MS))
        .expect("the shouter pump ran");
    assert!(!report.capped, "the shouter drain hit a cap");

    dh_compare("adjust-outside", &dh_takes(&log, 0), &section.says);
    // The shout landed nothing: the presence is untouched, read through the same
    // production path the `get-health` section compares.
    assert_eq!(
        dh_health_answer(
            &dh_call(
                &frame,
                dh_health_call(DH_SHOUTER_PART, DH_SHOUTER_ITEM, DH_TARGET_TEXT),
            ),
            "adjust-outside"
        ),
        section.health[0],
        "the refused adjust moved the health"
    );
    assert_eq!(
        dh_runstate(&thread, DH_SHOUTER_ITEM, "adjust-outside"),
        RunState::Waiting.name(),
        "the shouter did not come back to Waiting after the shout"
    );
}

/// The `adjust-range` section: the two silent refusals inside a real handler —
/// an index at the batch's length and a negative one
/// (`LSLSystemAPI.cs` 20152) — which leave the 10.0 to land unadjusted. The
/// health is therefore 90.0 and not the 96.0 the `damage-enabled` section lands,
/// and the two together are what tells an adjust that worked from one that was
/// refused.
#[test]
fn the_adjust_range_section_lets_the_amount_land_unadjusted() {
    let recording = dh_recording();
    let section = recording.section("adjust-range");
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("range-hud"), dh_script_hash("damager")],
        "the adjust-range section is not the recording of damage-health-range-hud.lsl \
         and damage-health-damager.lsl; the range hud is the one that refuses both \
         indices, so its source has to be the one that ran"
    );
    assert_eq!(section.says.len(), 4, "the section's four says");

    let (mut scene, script) = dh_worn_scene(
        vec![
            dh_group(vec![dh_part(DH_HUD_PART, Some(DH_HUD_ITEM))]),
            dh_group(vec![dh_part(DH_DAMAGER_PART, None)]),
        ],
        true,
    );
    let (log, sink) = dh_sink("adjust-range");
    dh_worn_start(
        &script,
        DH_HUD_PART,
        DH_HUD_ITEM,
        dh_lsl("range-hud"),
        "adjust-range",
        sink,
    );
    // The seat, and the walk's own source: the root the presence wears and the
    // LSL item ids `PhloxEngine.AttachmentScripts` (`PhloxEngine.cs` 1939-1956)
    // enumerates off it. The delivery reads the same two, so a seat that wrote
    // only one half, or a stored row the LSL-text filter skips, posts nothing and
    // the section's says and health go red. `Scene::worn_script_items` itself is
    // private to its own module and not reachable from here, so the two facts it
    // is built from are what is asserted.
    let hud = dh_seat(&scene, DH_HUD_PART, 1);
    assert_eq!(
        scene.attachments_count(dh_target()),
        1,
        "the presence wears more than the one hud this section's handler answers"
    );
    assert_eq!(
        scene.objects.group_script_items(hud),
        vec![Uuid::from_u128(DH_HUD_ITEM)],
        "the worn root's script items are not the hud's, so the delivery's walk resolves nothing"
    );

    let caller = std::thread::current().id();
    dh_drive(&script, || {
        let wait = scene.ll_damage(
            (Uuid::from_u128(DH_DAMAGER_PART), Uuid::from_u128(DH_OWNER)),
            dh_target(),
            10.0,
            0,
            caller,
        );
        dh_wait_and_land(&mut scene, wait);
    });

    dh_compare("adjust-range", &dh_takes(&log, 0), &section.says);
    assert_eq!(
        dh_presence_health(&scene),
        section.health[0],
        "a refused adjust changed the amount that landed"
    );
    assert_eq!(
        section.health[0], 90.0,
        "the recorded health is not 100 minus the unadjusted 10.0"
    );
    assert_eq!(
        dh_runstate(&script, DH_HUD_ITEM, "adjust-range"),
        RunState::Waiting.name(),
        "the handler did not come back to Waiting after the two refusals"
    );
}

// ── The lane path, beside the ten sections ───────────────────────────────────

/// The `set-health` section's first call, across the lane.
///
/// `healer-50`'s `touch_start` raises `llSetHealth`, and the call leaves LSL and
/// crosses the lane the frame's OWN start registered: `run.rs` installs
/// `scene_damage_health::damage_lane_factory` on the script thread it creates at
/// startup, and the thread registers `llDamage` and `llSetHealth` per session at
/// region start (`thread.rs` 6596-6602). This rig reaches that registration and
/// installs no factory of its own — [`dh_frame`] opens a real [`TerrainFrame`],
/// whose worker spawns `run::run`, and [`dh_thread`] reads the thread back off
/// it — so what runs is the wiring and not a copy of it.
///
/// Three things are compared, and the exact one is the door's own announcement.
/// The call lands a damage of 50.0 and the door writes `SendHealth`, which is the
/// viewer feed's `AvatarPacket::Health`: one packet for one call, compared **as
/// the bits the script named** — `50.0f32` is `0x4248_0000`, and a wire that
/// swapped a NaN pattern in, carried a signed zero or carried some other value
/// would each read as a different word. That packet is also the recording's
/// `send 50`. The caller's completion is the pin's own `Waiting`, which the
/// section records beside `health 50` and which the raw-scene rig cannot read at
/// all because it holds no caller session.
///
/// The presence's health read back through the frame's scene-call door is
/// compared for direction only, and the reason is the pin's own: the heal tick
/// adds `heal_rate * frame_time` — 0.5 × 0.0909, so 0.04545 — on every frame
/// after the health leaves the default, and the frame loop runs on its own thread
/// while this test waits for the announcement. The door writes its announcement
/// at the landing, before any tick, so the packet holds the value the script
/// named and a later read of the presence does not. [`dh_await_sent`] records
/// that, and the measurement that forced it is in the module doc.
///
/// What is NOT claimed: `50.0` is an integral literal, so a wire that narrowed a
/// float to an integer carries the same `50.0` and this rig cannot tell the two
/// apart. The bit compare rules out a wrong value, a NaN pattern and a signed
/// zero; it does not rule out a narrowing of a value that has no fraction, and
/// the recording names no fractional health on this path, so there is nothing
/// here to rule it with.
#[test]
fn the_lane_carries_the_healers_call_and_lands_the_recorded_health() {
    let recording = dh_recording();
    let section = recording.section("set-health");
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("healer-50"), dh_script_hash("healer-75")],
        "the set-health section is not the recording of the two healer sources"
    );
    assert_eq!(
        section.health.len(),
        2,
        "the section's two health witnesses"
    );

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_HEALER_PART,
        Some(DH_HEALER_ITEM),
    )])]);
    let feed = dh_rooted(&frame, dh_target(), false);
    frame
        .set_invulnerable(dh_target(), false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .allow_damage(Some(true))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (log, sink) = dh_sink("the lane llSetHealth");
    let thread = dh_start(
        &frame,
        DH_HEALER_PART,
        DH_HEALER_ITEM,
        dh_lsl("healer-50"),
        "the lane llSetHealth",
        sink,
    );

    // The touch raises the call. Nothing wears a prim here, so the door posts
    // nothing, waits for nothing, and the amount lands as it stands.
    dh_touch(&thread, DH_HEALER_ITEM, DH_BASE_MS, "the lane llSetHealth");
    let sent = dh_await_sent(&feed, "the lane llSetHealth");

    // The caller's completion, as the pin spells it and as the section records
    // it beside `health 50`: the deferred call returned.
    assert_eq!(
        dh_runstate(&thread, DH_HEALER_ITEM, "the lane llSetHealth"),
        RunState::Waiting.name(),
        "the caller's run state after the lane's llSetHealth is not the pin's Waiting"
    );

    // One call, one announcement: the section records `sends 2` for its two
    // calls, so one call is one send, and the heal tick's own send rule — a
    // change of more than 1.0 — adds nothing to a 0.04545 tick.
    assert_eq!(
        section.send_count,
        Some(2),
        "the section's send count is not the two calls it makes"
    );
    assert_eq!(section.sends.len(), 2, "the section's two send witnesses");
    assert_eq!(
        sent.len(),
        1,
        "the lane's llSetHealth announced {} healths and the pin's one call sends one",
        sent.len()
    );

    // The health the door landed, as the bits the script named. The packet is
    // the section's `send 50` line and not merely equal to its `health 50`.
    assert_eq!(
        sent[0].to_bits(),
        section.sends[0].to_bits(),
        "the lane's llSetHealth did not land the recorded health as the bits the script named: \
         Ferroan {:?} (0x{:08x}), the pin recorded {:?} (0x{:08x})",
        sent[0],
        sent[0].to_bits(),
        section.sends[0],
        section.sends[0].to_bits()
    );
    assert_eq!(
        section.sends[0], 50.0,
        "the recorded send after the first call is not 50, so the compare above proves nothing"
    );
    assert_eq!(
        sent[0].to_bits(),
        50.0f32.to_bits(),
        "the health the door announced is not the 50.0 the script's own literal names"
    );

    // And the frame's own door answers a health that left the default and moved
    // toward the recorded one rather than past it. This read is not the landing
    // value and is not compared as one; the heal tick has run on the frames
    // between the landing and here, which is what [`dh_await_sent`] is for.
    let read = dh_health_through(
        &frame,
        DH_HEALER_PART,
        DH_HEALER_ITEM,
        "the lane llSetHealth",
    );
    assert!(
        read >= section.health[0] && read < HEALTH_DEFAULT,
        "the lane's llSetHealth did not leave the presence between the recorded {} and the \
         default: read {:?}",
        section.health[0],
        read
    );
    assert!(
        dh_takes(&log, 0).is_empty(),
        "the healer said something, and the set's two healer sources say nothing"
    );
}

/// The lane's refusal, which the recording holds no line for.
///
/// `DamageHealth.cs` records one refused key and it rides `llGetHealth`, a scene
/// call and not a lane one, so the source is [`DH_LANE_REFUSED_SRC`], this
/// replay's own, and it is disclosed as such rather than passed off as a
/// recording. The pin's `llSetHealth` returns at `LSLSystemAPI.cs` 20159-20160
/// when `UUID.TryParse` refuses the key, before it touches the world; `key_arg`'s
/// `Ok(None)` is the same refusal on this side, and the body answers the void
/// outcome without sending anything to the frame.
///
/// The witness is that the health did not move and nothing was announced, over a
/// window longer than the door's bound wait. It is not a request counter — the
/// frame exposes none, and the body returns before the send — and that has one
/// limit worth stating plainly: an implementation that accepted a refused key and
/// resolved it to some OTHER uuid would also land nothing here. The mutation
/// battery for this property therefore maps the refusal onto the presence the
/// script named, which is the only acceptance this rig can see.
#[test]
fn the_lane_answers_a_refused_key_without_moving_the_health() {
    let recording = dh_recording();
    let section = recording.section("set-health");
    // The gate and the amount are the section's own: the call is the healer's
    // with its key swapped for one the parser refuses.
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(
        section.health[0], 50.0,
        "the section's first health witness is not the amount the refused call names"
    );

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_HEALER_PART,
        Some(DH_HEALER_ITEM),
    )])]);
    let feed = dh_rooted(&frame, dh_target(), false);
    frame
        .set_invulnerable(dh_target(), false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .allow_damage(Some(true))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (log, sink) = dh_sink("the lane refusal");
    let thread = dh_start(
        &frame,
        DH_HEALER_PART,
        DH_HEALER_ITEM,
        DH_LANE_REFUSED_SRC,
        "the lane refusal",
        sink,
    );
    dh_touch(&thread, DH_HEALER_ITEM, DH_BASE_MS, "the lane refusal");
    dh_window(&frame, 1_000);

    let landed = dh_health_through(&frame, DH_HEALER_PART, DH_HEALER_ITEM, "the lane refusal");
    assert_eq!(
        landed.to_bits(),
        HEALTH_DEFAULT.to_bits(),
        "a key the parser refused moved the health: Ferroan {:?} (0x{:08x}), \
         the default is {:?} (0x{:08x})",
        landed,
        landed.to_bits(),
        HEALTH_DEFAULT,
        HEALTH_DEFAULT.to_bits()
    );
    assert!(
        dh_health_packets(&feed).is_empty(),
        "a key the parser refused announced a health to the viewer"
    );
    assert_eq!(
        dh_runstate(&thread, DH_HEALER_ITEM, "the lane refusal"),
        RunState::Waiting.name(),
        "the refused call did not answer: the caller's session is not back at Waiting"
    );
    assert!(
        dh_takes(&log, 0).is_empty(),
        "the refusal shouted, and the pin's returns without saying anything"
    );
}

/// The `llDamage` twin across the lane.
///
/// `damage-health-damager.lsl` is `touch_start` → `llDamage(target, 10.0, 0)`,
/// and the rig seats it with no worn prim, so the door posts nothing and the
/// 10.0 lands unadjusted at 90.0. That is the number the `adjust-range` section
/// records, from a handler that refused to adjust; the two rigs reach it
/// differently and both are kept, because that one wears a refusing handler and
/// drives [`Scene::ll_damage`] directly while this one wears nothing and crosses
/// the lane, so `ll_damage_body`, `Request::LlDamage` and the frame's handler
/// run here for the first time.
///
/// `int_arg`'s narrowing is NOT witnessed by this test and the module doc says
/// so: nothing in the landing path reads the damage type, so a mis-narrowed one
/// lands the same health. What the three arguments in order do buy is that a body
/// reading the wrong index faults, and that a wrong float moves the health.
#[test]
fn the_lane_carries_the_damagers_call_and_lands_the_unadjusted_amount() {
    let recording = dh_recording();
    let section = recording.section("adjust-range");
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(section.health.len(), 1, "the section's one health witness");
    assert_eq!(
        section.send_count,
        Some(1),
        "the section's send count is not the one call this rig makes"
    );
    assert_eq!(section.sends.len(), 1, "the section's one send witness");

    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_DAMAGER_PART,
        Some(DH_DAMAGER_ITEM),
    )])]);
    let feed = dh_rooted(&frame, dh_target(), false);
    frame
        .set_invulnerable(dh_target(), false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .allow_damage(Some(true))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (log, sink) = dh_sink("the lane llDamage");
    let thread = dh_start(
        &frame,
        DH_DAMAGER_PART,
        DH_DAMAGER_ITEM,
        dh_lsl("damager"),
        "the lane llDamage",
        sink,
    );
    dh_touch(&thread, DH_DAMAGER_ITEM, DH_BASE_MS, "the lane llDamage");
    let sent = dh_await_sent(&feed, "the lane llDamage");

    // The amount the door landed, as the bits the script named. The packet is
    // the section's `send 90` line and not merely equal to its `health 90`: the
    // door writes `SendHealth` at the landing, before any heal tick, so this is
    // the value the 10.0 produced and not a later reading of it.
    assert_eq!(
        sent.len(),
        1,
        "the lane's llDamage announced {} healths and the section's one call sends one",
        sent.len()
    );
    assert_eq!(
        sent[0].to_bits(),
        section.sends[0].to_bits(),
        "the lane's llDamage did not land the unadjusted amount the section recorded: \
         Ferroan {:?} (0x{:08x}), the pin recorded {:?} (0x{:08x})",
        sent[0],
        sent[0].to_bits(),
        section.sends[0],
        section.sends[0].to_bits()
    );
    assert_eq!(
        section.sends[0], 90.0,
        "the recorded send is not 100 minus the unadjusted 10.0"
    );
    assert_eq!(
        sent[0].to_bits(),
        90.0f32.to_bits(),
        "the health the door announced is not the 90.0 the 10.0 leaves"
    );

    // The caller's completion. The `adjust-range` section records no run state
    // for the damager — it is not a script that section rez's — so this is the
    // property and not a recorded line.
    assert_eq!(
        dh_runstate(&thread, DH_DAMAGER_ITEM, "the lane llDamage"),
        RunState::Waiting.name(),
        "the caller's session did not come back to Waiting after the lane's llDamage"
    );

    // The presence's health, for direction only: the heal tick has run on the
    // frames between the landing and here, which is what [`dh_await_sent`] is
    // for. The section's `health 90` is the same number as its `send 90`, and
    // this read is between the two and past the first.
    let read = dh_health_through(
        &frame,
        DH_DAMAGER_PART,
        DH_DAMAGER_ITEM,
        "the lane llDamage",
    );
    assert!(
        read >= section.health[0] && read < HEALTH_DEFAULT,
        "the lane's llDamage did not leave the presence between the recorded {} and the \
         default: read {:?}",
        section.health[0],
        read
    );
    assert!(
        dh_takes(&log, 0).is_empty(),
        "the damager said something, and the set's damager source says nothing"
    );
}

/// A script number past the f32 range crosses the lane as the pin's infinity,
/// and the door floors the health on it.
///
/// No line of `damage-health.txt` witnesses this: the set's ten scripts carry
/// in-range amounts, so the source is [`dh_lane_huge_src`], this replay's own,
/// and it is disclosed as such rather than passed off as a recording. The pin
/// narrows a script number through `Convert.ToSingle`, whose fall-through arm
/// answers `Infinity` for `1e300`; Ferroan's lane narrows through
/// `narrow_to_float` (`executor.cpp`), which answers the same infinity, and the
/// door saturates the health at zero rather than past it.
///
/// What the test is for is the rule, and the wrong implementations it separates:
/// a lane that refused an out-of-range number would send no packet at all, and
/// one that narrowed it to a NaN would announce a NaN, so both redden the two
/// assertions below. Mutating `narrow_to_float`'s two saturation arms to answer
/// `0.0` instead reddens the first as well, because an amount of zero lands
/// nothing and announces the default. What no test on x86-64 or ARM64 can show
/// is the plain `static_cast<float>` the lane's float arm took before this row's
/// review: on both targets that cast saturates to the same infinity, so the
/// undefined cast and the defined helper agree everywhere the CI runs. The
/// change the review asked for is the removal of the undefined cast and the one
/// rule the two damage floats now cross by, and this test is the guard that
/// keeps it.
#[test]
fn the_lane_carries_a_number_past_the_float_range_as_the_pins_infinity() {
    let frame = dh_frame(vec![dh_group(vec![dh_part(
        DH_DAMAGER_PART,
        Some(DH_DAMAGER_ITEM),
    )])]);
    let feed = dh_rooted(&frame, dh_target(), false);
    frame
        .set_invulnerable(dh_target(), false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .allow_damage(Some(true))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (log, sink) = dh_sink("the lane past the range");
    let thread = dh_start(
        &frame,
        DH_DAMAGER_PART,
        DH_DAMAGER_ITEM,
        &dh_lane_huge_src(),
        "the lane past the range",
        sink,
    );
    dh_touch(
        &thread,
        DH_DAMAGER_ITEM,
        DH_BASE_MS,
        "the lane past the range",
    );
    let sent = dh_await_sent(&feed, "the lane past the range");

    assert_eq!(
        sent.len(),
        1,
        "the out-of-range amount announced {} healths; a lane that refused it \
         announces none, and one that narrowed it to a NaN announces a NaN",
        sent.len()
    );
    assert_eq!(
        sent[0], 0.0,
        "the infinity did not floor the health: the door announced {:?}",
        sent[0]
    );
    assert_eq!(
        dh_runstate(&thread, DH_DAMAGER_ITEM, "the lane past the range"),
        RunState::Waiting.name(),
        "the caller's session did not come back to Waiting after the \
         out-of-range call"
    );
    assert!(
        dh_takes(&log, 0).is_empty(),
        "the caller said something, and this replay's source says nothing"
    );
}

/// Wait, bounded, for one held session's run state to read `want`, and hand the
/// state back.
///
/// The state a lane's deferred call leaves is not written at the same instant as
/// the door's announcement: the body returns on the drain worker, the completion
/// reaches the session on the script thread's own pass, and that pass is later
/// than the `AvatarPacket::Health` the landing writes. Reading the state once
/// can therefore read the state before the resume, so the read is bounded rather
/// than single and a session that never resumes still fails by name.
fn dh_await_runstate(thread: &ScriptThread, item: u128, what: &str, want: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = dh_runstate(thread, item, what);
        if state == want {
            return state;
        }
        if Instant::now() >= deadline {
            panic!(
                "the {what} session's run state is still {state} after ten seconds and not {want}"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The lane path against a worn handler that needs the frame: `llDamage` over
/// `Request::LlDamage` on a live frame, answered by an `on_damage` on a worn
/// attachment that makes a scene call and then `llAdjustDamage`s.
///
/// This is the shape the review's fix asks for and the recording holds no line
/// for: [`dh_lane_scene_call_hud_src`] is this replay's own text, disclosed as
/// such beside it, because the set's `damage-health-hud.lsl` makes no scene call.
/// What **is** compared comes from the recording — `damage-enabled` records
/// `health 96`, `sends 1` and `send 96` for a 10.0 damage an adjusting handler
/// rewrites to 4.0 — and the section's gate and its two script hashes are checked
/// first, so the numbers this test lands are the ones the pin recorded.
///
/// The witness is the **ordering**, and not only the outcome. The handler reads
/// the presence's health before the batch lands, so its `read 100` line is a
/// scene call the frame answered while the door's wait was still running, and
/// the health it announces is 96.0 and not 90.0 — the adjusted amount and not
/// the unadjusted one. A door that waits on the frame thread instead cannot
/// produce either: the frame is inside the `Request::LlDamage` arm when the
/// handler's `llGetHealth` arrives, the bound at `PhloxEngine.cs` 1888 expires
/// with the handler still parked on `Request::ScriptScene`, the batch lands as
/// 10.0, and the read answers 96.
///
/// The pump is [`dh_drive`]'s and it is not decoration. A handler only runs on a
/// drive, and the drive has to be running while the lane worker holds the bound,
/// which is the shape the pin's harness has: the scheduler runs the handler
/// while `OnAvatarDamage` waits. The caller prim is unworn, so the delivery's
/// walk resolves the handler and nothing else, and the handler's four says are
/// the whole of what the log holds.
#[test]
fn the_lane_answers_a_handler_that_scene_calls_before_the_batch_lands() {
    let recording = dh_recording();
    let section = recording.section("damage-enabled");
    assert_eq!(section.allow_damage, Some(true), "the section's gate");
    assert_eq!(
        section.scripts,
        vec![dh_script_hash("hud"), dh_script_hash("damager")],
        "the damage-enabled section is not the recording of damage-health-hud.lsl \
         and damage-health-damager.lsl, in the order the section rez's them"
    );
    assert_eq!(
        section.health[0], 96.0,
        "the recorded health is not 100 minus the handler's adjusted 4.0, so the \
         compare below would prove nothing"
    );
    assert_eq!(
        section.sends,
        vec![96.0],
        "the section's one send witness is not the adjusted health"
    );

    let frame = dh_frame(vec![
        dh_group(vec![dh_part(DH_HUD_PART, Some(DH_HUD_ITEM))]),
        // The caller's own prim, worn by nobody: a plain prim in the scene whose
        // local id the entry carries, as `llDamage` resolves it before it touches
        // the world (`LSLSystemAPI.cs` 21737's host).
        dh_group(vec![dh_part(DH_DAMAGER_PART, Some(DH_DAMAGER_ITEM))]),
    ]);
    let feed = dh_rooted(&frame, dh_target(), false);
    frame
        .set_invulnerable(dh_target(), false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .allow_damage(Some(true))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (log, sink) = dh_sink("the lane scene call");
    // The handler first, in the order the section rez's them, then the caller.
    // Both ride one sink, and the caller's source says nothing, so every line
    // the log holds is the handler's.
    let thread = dh_start(
        &frame,
        DH_HUD_PART,
        DH_HUD_ITEM,
        &dh_lane_scene_call_hud_src(),
        "the lane scene call",
        sink,
    );
    dh_start(
        &frame,
        DH_DAMAGER_PART,
        DH_DAMAGER_ITEM,
        dh_lsl("damager"),
        "the lane scene call",
        dh_sink_on(&log, "the lane scene call"),
    );
    // The seat, which no production request wears and `Request::Wear` exists
    // for. The delivery's walk reads it at raise time, so it is in place before
    // the touch and not merely before the landing, and `dh_wear`'s own answer is
    // the seat having written both halves. The hud is the only part seated, so
    // it is the only script the walk resolves: the caller prim is unworn and its
    // source says nothing, which is what makes every line the log holds the
    // handler's.
    dh_wear(&frame, DH_HUD_PART, 1);

    // The touch raises `llDamage`, and the pump runs while the lane worker holds
    // the bound: the handler is delivered, makes its scene call, is answered by
    // the frame and adjusts before the amounts land.
    thread
        .post_object(Uuid::from_u128(DH_DAMAGER_ITEM), dh_touch_start())
        .expect("the damager's touch post was accepted");
    let sent = dh_drive(&thread, || dh_await_sent(&feed, "the lane scene call"));

    // The handler's four lines in the pin's order, and the read's own number:
    // `100` is the health before the batch landed and `96` would be the health
    // after the bound expired with the handler still parked.
    let want: Vec<(i32, Vec<u8>)> = [
        (0, b"on_damage 1".to_vec()),
        (0, b"read 100".to_vec()),
        (0, b"adjusted".to_vec()),
        (0, b"final_damage 1".to_vec()),
    ]
    .to_vec();
    dh_compare("lane scene call", &dh_takes(&log, 0), &want);

    // The adjusted amount, as the bits the section recorded.
    assert_eq!(
        sent.len(),
        1,
        "the lane announced {} healths; one call is one send, as the section's \
         `sends 1` records",
        sent.len()
    );
    assert_eq!(
        sent[0].to_bits(),
        section.sends[0].to_bits(),
        "the lane's llDamage did not land the recorded health as the bits the \
         section recorded: Ferroan {:?} (0x{:08x}), the pin recorded {:?} (0x{:08x})",
        sent[0],
        sent[0].to_bits(),
        section.sends[0],
        section.sends[0].to_bits()
    );
    assert_eq!(
        sent[0].to_bits(),
        96.0f32.to_bits(),
        "the health the door announced is not 100 minus the handler's adjusted 4.0"
    );

    // The two run states the pin's shape fixes: the handler is back at Waiting
    // after its four lines, and the caller is back at Waiting because the pin's
    // `CompleteSyscall` follows `ApplyDamage` inside the deferred delegate
    // (`SyscallShim.cs` 7173-7174).
    assert_eq!(
        dh_await_runstate(
            &thread,
            DH_HUD_ITEM,
            "the lane scene call",
            RunState::Waiting.name()
        ),
        RunState::Waiting.name(),
        "the worn handler did not come back to Waiting after the door ran"
    );
    assert_eq!(
        dh_await_runstate(
            &thread,
            DH_DAMAGER_ITEM,
            "the lane scene call",
            RunState::Waiting.name()
        ),
        RunState::Waiting.name(),
        "the caller did not come back to Waiting after the deferred call"
    );

    // And the presence's health, read back through the frame's own scene-call
    // door, for direction only: the heal tick has run on the frames between the
    // landing and here, which is why the announcement above is the exact witness
    // and this read is not.
    let read = dh_health_through(
        &frame,
        DH_DAMAGER_PART,
        DH_DAMAGER_ITEM,
        "the lane scene call",
    );
    assert!(
        read >= section.health[0] && read < HEALTH_DEFAULT,
        "the lane's llDamage did not leave the presence between the recorded {} and \
         the default: read {:?}",
        section.health[0],
        read
    );
}
