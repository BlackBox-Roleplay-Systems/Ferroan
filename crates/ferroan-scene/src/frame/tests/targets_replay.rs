// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q466's (P4.G8.3) target recording against the pin:
//! `fixtures/script-oracle/targets.txt`, written by `tools/script-oracle` from a
//! real Phlox engine on the Tranquillity pin at
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, replayed here on the Ferroan
//! frame through the region-start path — the entry the production region start
//! runs and the entry the bridge's part owner serves (D39: the frame owns the
//! scene state, and the script thread blocks for the answer while this frame
//! thread answers its own request loop).
//!
//! The row's four calls are `LSLSystemAPI.cs` 11176-11202 at Pin10 (`llTarget`,
//! `llTargetRemove`, `llRotTarget`, `llRotTargetRemove`), into
//! `SceneObjectGroup`'s two waypoint registries and their shared eight-per-script
//! cap (6264-6367), and the region's per-frame walk reads them: `Scene`'s
//! `CheckAtTargets` (`Scene.cs` 2060-2082) over one root's
//! `SceneObjectGroup.CheckAtTargets` (6389-6479). The pin's own oracle harness
//! never runs `Scene.Update`, and its targets test raises
//! `group.CheckAtTargets()` by hand (`YEngineTargetsStateChangeTests.cs` 133,
//! 147 and 179), so this replay holds the frame's automatic walk off —
//! `Scene.Update`'s call at 1832 has no `Frame % n` gate and would post to the
//! same queues a hand raise fills — and raises it through
//! [`TerrainFrame::target_walk`] exactly where the recording's `check` lines put
//! it.
//!
//! Five sections, one frame each, and what each one is for. Two facts run through
//! all of them and are worth stating first, because every count below depends on
//! them:
//!
//! * The `at` list is a `List<scriptPosTarget>` — **one** event per reached
//!   waypoint, in registry order (6394, 6403-6404, 6415-6422) — while the `not at`
//!   set is a `HashSet<UUID>` keyed by the **script** (6395). A reach removes the
//!   script's entry (6405) and a later miss adds it back (6409-6410), so whether
//!   `not_at_target` fires depends on the last waypoint the script registered
//!   that the check judged, not on whether any of them missed.
//! * The two kinds store their tolerance differently. The position kind stores it
//!   **squared** (`tolerance = tolerance * tolerance`, 6322) and the rotation kind
//!   stores its own **raw in radians** (6270). A negative position tolerance is
//!   therefore its own square and rejects nothing, while a negative rotation
//!   tolerance rejects every pose. The recording's `extreme` section is that
//!   asymmetry witnessed: `llTarget(p, -2.0)` answers `at_target` and
//!   `llRotTarget(p, -2.0)` answers `not_at_rot_target` in the same check.
//!
//! * `pos` — four position waypoints of one script and the removal of the last,
//!   then four checks. The first is a reach with no miss beside it even though
//!   one waypoint missed on the way (the set's removal at 6405), then a move to
//!   1.5 m from two of them, a move to 3 m that leaves exactly one reached at its
//!   **inclusive** squared boundary — 1 m from a 1 m tolerance, the `<=` at 6401 —
//!   beside a `not_at_target` from the same check, and the move back.
//! * `rot` — the mirror in rotation: four waypoints, one removed, a turn to a
//!   half turn about Z and back. The 0.2/−0.98 waypoint is reached through the
//!   pin's `2π` wrap (6446-6447), which makes this the row's most load-bearing
//!   arithmetic: `2 * Math.Acos` over a dot product the pin clamps nothing
//!   (TB410). Its second check is the ordering fact in the other direction — a
//!   miss, a reach and a miss, so the last miss stands and `not_at_rot_target`
//!   fires beside the reach.
//! * `cap` — nine registrations of one script, four position and five rotation,
//!   against the shared cap of eight. The ninth evicts the oldest handle, which is
//!   a **position** one, and the eviction tries the rotation registry first and
//!   falls back to the position registry (6283-6285) — the reverse of `llTarget`'s
//!   (6335-6336). The evicted handle is the one absent from the check's answers
//!   and from the state lines.
//! * `slot` — a registration, a removal and a refill. .NET's `Dictionary` frees a
//!   slot and the next `Add` reuses it, so the refilled waypoint enumerates
//!   **before** the older one and the freed slot answers its `at_target` first. An
//!   append-only registry answers the two in the other order, and this section's
//!   `state` line names that order outright: `720004 720003`, where the allocator
//!   handed out `720004` after `720003`.
//! * `extreme` — the rows a plain literal reaches and no stub can fake: an
//!   infinite tolerance (reaches everywhere), a NaN target and a NaN tolerance
//!   (always miss, since `NaN <= x` is false both ways), a negative tolerance of
//!   each kind, and a zero tolerance (reaches only at a bit-identical pose). Both
//!   non-finite values are made at run time, `llPow(0.0,-1.0)` and
//!   `llSqrt(-1.0)`, because the Phlox compiler refuses infinity literals (TB309)
//!   and dedups its float constant pool by `List.IndexOf`, so every zero literal
//!   in a script takes the sign of the first one (TB310);
//!   `fixtures/script-oracle/expr.txt` already records both routes as
//!   `pow_zero_neg1 Infinity` and `sqrt_neg NaN`. Its first check has no
//!   `not_at_target` and one `not_at_rot_target`, which is the position kind's
//!   last reach cancelling its two NaN misses against the rotation kind's two
//!   negative and NaN misses standing.
//!
//! The replay drives each section the way the pin's harness drives its run. The
//! region start runs the entry — the registrations, the removal and the script's
//! own exact `F`, `V` and `Q` text — and those says are compared against the
//! start's answer, which is also what the recording's leading `said` lines are.
//! The recorded `move`/`rotate` lines then move the stored part through the
//! production edit path, the `apply_change` the frame's own prim-edit handler
//! runs, in the shape `keyframed_replay.rs`'s `move_part` runs it; the recorded
//! `check` lines raise the walk; and the pump delivers the posts the walk made.
//! Every said line is compared byte for byte in the run's order and in both
//! directions, so a handle, a pose, an angle rule or a guard one ulp or one call
//! off fails, and the two `state` lines are read back through
//! [`StoredScene::targets_of`] and compared in enumeration order.
//!
//! The counter is seeded from the recording, not from a literal. The pin's harness
//! writes `m_lastAllocatedLocalId` back to 720000 (`SceneBase.cs` 104) and then
//! creates the group, which draws 720001 from the same counter, so the first
//! handle the scripts answer is 720002 and every section's handles are the
//! recording's own. [`TerrainFrame::seed_local_ids`] puts the next allocation
//! there, one below the recorded first handle.
//!
//! The rules the recording cannot carry alone are tested beside it, each one a
//! wrong implementation's fingerprint: the inclusive boundary at exactly the
//! range, the not-at's once-per-check shape and the check after it, a reach
//! cancelling the same script's earlier miss, the cap's eviction of the oldest
//! registration, the two kinds' opposite answers to a negative tolerance, and the
//! gone part's null host, and the post gate's two sides: a script declaring no
//! handler for an event takes no post for it, and one declaring a single kind
//! takes that kind's event and no other's. They run the full path — a started
//! script's own calls through the bridge, the frame's walk, the pump and the
//! sink, or for the gate's two the walk and the posted queue it leaves — so a
//! handler that answers but never registers, or registers but never posts,
//! fails them.
//!
//! `targets-*.lsl` are the five scripts the recording is of; the recording's
//! per-section `script` line ties each to its own input file by hash, and
//! `targets.sha256` covers the recording itself.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};
use std::sync::mpsc;

/// The pin the recording is of (`REFERENCES.md`, `OpenSim-Tranquillity`), the
/// engine it names, and the two waits: the longest a drive may take, and the
/// quiet that ends a batch of says.
const TARGETS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const TARGETS_ENGINE: &str = "InWorldz.Phlox";
const TARGETS_WAIT: Duration = Duration::from_secs(90);
const TARGETS_SETTLE: Duration = Duration::from_millis(500);

/// The frozen clock reading the pump drives at. The row's scripts never read the
/// clock; the freeze only makes the drain deterministic, as the time replay's
/// does.
const TARGETS_BASE_MS: u64 = 4096;

/// The replay's part and item ids, drawn from the row's number and in no line of
/// the recording.
const TARGETS_ROOT_UUID: u128 = 0x4660_0001;
const TARGETS_ITEM: u128 = 0x4660_0011;

/// Where every section's part starts and the moves it makes between checks
/// (`Targets.cs`'s `TargetsAt`, `TargetsMoveNear`, `TargetsMoveFar`): round and
/// binary-exact, so every distance and squared tolerance is an exact float on both
/// engines and the inclusive boundary at 1 m is a boundary and not an ulp.
const TARGET_AT: [f32; 3] = [100.0, 100.0, 20.0];
const MOVE_NEAR: [f32; 3] = [101.5, 100.0, 20.0];
const MOVE_FAR: [f32; 3] = [103.0, 100.0, 20.0];

/// The rotations the rot section turns the part between checks: exact in binary,
/// and the edit path's normalize leaves a unit quaternion's bits alone.
const ROT_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const ROT_Z180: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// The five section scripts, the recording's `Inputs`.
const POS_SCRIPT: &str = include_str!("../../../../../fixtures/script-oracle/targets-pos.lsl");
const ROT_SCRIPT: &str = include_str!("../../../../../fixtures/script-oracle/targets-rot.lsl");
const CAP_SCRIPT: &str = include_str!("../../../../../fixtures/script-oracle/targets-cap.lsl");
const SLOT_SCRIPT: &str = include_str!("../../../../../fixtures/script-oracle/targets-slot.lsl");
const EXTREME_SCRIPT: &str =
    include_str!("../../../../../fixtures/script-oracle/targets-extreme.lsl");

/// The five section scripts beside the names the recording's `section` lines
/// carry.
const SCRIPTS: [(&str, &str); 5] = [
    ("pos", POS_SCRIPT),
    ("rot", ROT_SCRIPT),
    ("cap", CAP_SCRIPT),
    ("slot", SLOT_SCRIPT),
    ("extreme", EXTREME_SCRIPT),
];

/// One recorded line the replay acts on: a said line (bytes), a move of the part
/// to a pose, a turn of it, or a check. The order is the run's order.
enum Action {
    Said(Vec<u8>),
    Move([f32; 3]),
    Rotate([f32; 4]),
    Check,
}

/// The section's state lines: the two registries' handles in enumeration order.
#[derive(Default)]
struct TargetsState {
    pos_handles: Vec<i32>,
    rot_handles: Vec<i32>,
}

/// One recorded section: its name, its script, the handles its entry answered,
/// its lines in run order, the state it ends in, and the queue count it left.
struct TargetsSection {
    name: String,
    script: &'static str,
    reg_handles: Vec<i32>,
    actions: Vec<Action>,
    state: TargetsState,
    queue: usize,
}

/// The ten line families the recording is allowed to hold, and the count each
/// carries over all five sections: one pin, five sections each with an engine
/// line and a script line, 43 says, 11 checks, 4 moves, 2 turns, the 10 state
/// lines (two per section) and 5 queue lines — 91 lines in all. A family the
/// parse does not know fails at the parse; a family renamed or dropped fails the
/// census; a line added to any family fails its count.
const TARGETS_FAMILIES: [(&str, usize); 10] = [
    ("pin", 1),
    ("section", 5),
    ("engine", 5),
    ("script", 5),
    ("said", 43),
    ("check", 11),
    ("move", 4),
    ("rotate", 2),
    ("state", 10),
    ("queue", 5),
];

/// One row of [`TARGETS_SHAPE`], under a name because `clippy::type_complexity`
/// refuses the five-field tuple where a `static` carries it, and because the
/// `'static` the row's references need cannot be spelled on the `static` itself:
/// a static's references are `'static` by default, which
/// `clippy::redundant_static_lifetimes` refuses there and leaves alone in an
/// alias.
type Shape = (
    &'static str,
    &'static [[f32; 3]],
    &'static [[f32; 4]],
    usize,
    usize,
);

/// Each section's shape: the moves it makes, the turns it makes, how many checks
/// it raises and how many lines those checks answer. A section the recording
/// dropped a case from fails here by name, before the replay runs.
static TARGETS_SHAPE: [Shape; 5] = [
    ("pos", &[MOVE_NEAR, MOVE_FAR, TARGET_AT], &[], 4, 11),
    ("rot", &[], &[ROT_Z180, ROT_IDENTITY], 3, 8),
    ("cap", &[], &[], 1, 9),
    ("slot", &[], &[], 1, 4),
    ("extreme", &[MOVE_NEAR], &[], 2, 11),
];

/// The recording, parsed strictly and tied to the row.
fn targets_recording() -> Vec<TargetsSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/targets.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/targets.sha256");
    assert_eq!(
        targets_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut families: Vec<(&str, usize)> = Vec::new();
    let mut sections: Vec<TargetsSection> = Vec::new();
    let mut state: Option<TargetsState> = None;
    let mut actions: Vec<Action> = Vec::new();
    let mut reg_handles: Option<Vec<i32>> = None;
    let mut queue: Option<usize> = None;
    let mut section_name = String::new();

    for line in text.lines() {
        let mut words = line.split(' ');
        let family = words
            .next()
            .unwrap_or_else(|| panic!("a blank line in targets.txt"));
        assert!(
            TARGETS_FAMILIES.iter().any(|(name, _)| *name == family),
            "unknown line {family:?} in targets.txt"
        );
        match families.iter_mut().find(|(name, _)| *name == family) {
            Some(slot) => slot.1 += 1,
            None => families.push((family, 1)),
        }
        match family {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(TARGETS_PIN),
                    "targets.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                if !section_name.is_empty() {
                    finish(
                        &mut sections,
                        &section_name,
                        &mut actions,
                        state.take(),
                        reg_handles.take(),
                        queue.take(),
                    );
                }
                section_name = words.next().expect("a section line has no name").to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                state = Some(TargetsState::default());
            }
            "engine" => {
                assert_eq!(
                    words.next(),
                    Some(TARGETS_ENGINE),
                    "targets.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            "script" => {
                let hash = words.next().expect("a script line has no hash");
                assert_eq!(
                    hash,
                    targets_sha256(script_of(&section_name).as_bytes()),
                    "the {section_name} section is not the recording of its own script"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            "said" => {
                let channel = targets_int(&mut words, "said", "channel");
                let bytes = targets_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                if reg_handles.is_none() {
                    let entry = String::from_utf8_lossy(&bytes).into_owned();
                    let mut fields = entry.split(' ');
                    assert_eq!(
                        fields.next(),
                        Some("reg"),
                        "the {} section's first line is not a reg line: {entry}",
                        section_name
                    );
                    // Every handle the entry answered, in order. The pin's counter
                    // never recycles, so the run goes up by one and a gap is a
                    // registration the recording does not show.
                    let handles: Vec<i32> = fields
                        .map(|field| {
                            field.parse().unwrap_or_else(|error| {
                                panic!("the reg line's handle is not a number: {field}: {error}")
                            })
                        })
                        .collect();
                    assert!(
                        !handles.is_empty(),
                        "the {} section's reg line names no handle",
                        section_name
                    );
                    for pair in handles.windows(2) {
                        assert_eq!(
                            pair[1] - pair[0],
                            1,
                            "the {} section's handles do not run on: {handles:?}",
                            section_name
                        );
                    }
                    reg_handles = Some(handles);
                }
                actions.push(Action::Said(bytes));
            }
            "check" => {
                assert!(words.next().is_none(), "a check line has extra words");
                actions.push(Action::Check);
            }
            "move" => actions.push(Action::Move(targets_triple(&mut words, "move"))),
            "rotate" => actions.push(Action::Rotate(targets_quad(&mut words, "rotate"))),
            "state" => {
                let state = state.as_mut().expect("a state line before any section");
                let key = words
                    .next()
                    .unwrap_or_else(|| panic!("a state line has no key"));
                let handles: Vec<i32> = words
                    .map(|word| {
                        word.parse().unwrap_or_else(|error| {
                            panic!("a {key} handle is not a number: {word}: {error}")
                        })
                    })
                    .collect();
                match key {
                    "pos-targets" => state.pos_handles = handles,
                    "rot-targets" => state.rot_handles = handles,
                    other => panic!("unknown state {other} in targets.txt"),
                }
            }
            "queue" => {
                let count = targets_int(&mut words, "queue", "count");
                assert!(words.next().is_none(), "a queue line has extra words");
                queue = Some(usize::try_from(count).expect("the queue count is not negative"));
            }
            other => unreachable!("the census above admitted {other}"),
        }
    }
    assert!(!section_name.is_empty(), "targets.txt holds no sections");
    finish(
        &mut sections,
        &section_name,
        &mut actions,
        state.take(),
        reg_handles.take(),
        queue.take(),
    );

    // The family census, both directions.
    for (name, count) in &TARGETS_FAMILIES {
        let seen = families
            .iter()
            .find(|(family, _)| family == name)
            .unwrap_or_else(|| panic!("targets.txt holds no {name} line"));
        assert_eq!(
            seen.1, *count,
            "the {name} family carries {} lines, the replay expects {count}",
            seen.1
        );
    }
    assert_eq!(
        families.len(),
        TARGETS_FAMILIES.len(),
        "targets.txt holds a family the replay does not count: {families:?}"
    );

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["pos", "rot", "cap", "slot", "extreme"],
        "the recording's sections are not the five the oracle runs"
    );
    for section in &sections {
        // An absent queue line reads as a count that fails this check.
        assert_eq!(
            section.queue, 0,
            "the {} section left events queued",
            section.name
        );
        let moves: Vec<[f32; 3]> = section
            .actions
            .iter()
            .filter_map(|action| match action {
                Action::Move(at) => Some(*at),
                _ => None,
            })
            .collect();
        let rotates: Vec<[f32; 4]> = section
            .actions
            .iter()
            .filter_map(|action| match action {
                Action::Rotate(to) => Some(*to),
                _ => None,
            })
            .collect();
        let said = section
            .actions
            .iter()
            .filter(|action| matches!(action, Action::Said(_)))
            .count();
        let checks = section
            .actions
            .iter()
            .filter(|action| matches!(action, Action::Check))
            .count();
        let want = TARGETS_SHAPE
            .iter()
            .find(|(name, _, _, _, _)| *name == section.name)
            .unwrap_or_else(|| panic!("the replay has no {} section", section.name));
        assert_eq!(
            (moves.as_slice(), rotates.as_slice(), checks, said),
            (want.1, want.2, want.3, want.4),
            "the {} section's shape is not the replay's",
            section.name
        );
        // A handle is a position waypoint or a rotation waypoint and never both,
        // and none of them is below the counter's first answer. The two state
        // lines are the registries' own contents, so a handle in both lists, or
        // one the allocator never issued, is a registry that lost its kinds.
        for (list, kind, other) in [
            (
                &section.state.pos_handles,
                "position",
                &section.state.rot_handles,
            ),
            (
                &section.state.rot_handles,
                "rotation",
                &section.state.pos_handles,
            ),
        ] {
            for handle in list {
                assert!(
                    *handle >= section.reg_handles[0],
                    "the {} section's {kind} registry holds {handle}, below the entry's first handle {}",
                    section.name,
                    section.reg_handles[0]
                );
                assert!(
                    !other.contains(handle),
                    "the {} section holds {handle} as both a position and a rotation waypoint",
                    section.name
                );
            }
        }
    }
    sections
}

/// The script one section's `script` line hashes.
fn script_of(name: &str) -> &'static str {
    SCRIPTS
        .iter()
        .find(|(section, _)| *section == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} script"))
        .1
}

/// Close one section off, with the failure that names what the recording owes.
fn finish(
    sections: &mut Vec<TargetsSection>,
    section_name: &str,
    actions: &mut Vec<Action>,
    state: Option<TargetsState>,
    reg_handles: Option<Vec<i32>>,
    queue: Option<usize>,
) {
    let state =
        state.unwrap_or_else(|| panic!("the {} section records no state lines", section_name));
    let reg_handles = reg_handles.unwrap_or_else(|| {
        panic!(
            "the {} section's first line is not a reg line",
            section_name
        )
    });
    sections.push(TargetsSection {
        name: section_name.to_owned(),
        script: script_of(section_name),
        reg_handles,
        actions: std::mem::take(actions),
        state,
        queue: queue.unwrap_or(usize::MAX),
    });
}

fn targets_int<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str, field: &str) -> i32 {
    let word = words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no {field}"));
    word.parse()
        .unwrap_or_else(|error| panic!("a {what} {field} is not a number: {word}: {error}"))
}

fn targets_float<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> f32 {
    let word = words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no value"));
    // The tool writes its floats with .NET's round-trip `R` format and Rust's
    // parser is correctly rounded, so every text parses back to the exact float
    // it names — which is what makes the recorded poses and the recorded
    // tolerances the same numbers here as they were there.
    word.parse()
        .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"))
}

fn targets_triple<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    let mut value = [0f32; 3];
    for slot in value.iter_mut() {
        *slot = targets_float(words, what);
    }
    assert!(words.next().is_none(), "a {what} line has extra words");
    value
}

fn targets_quad<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 4] {
    let mut value = [0f32; 4];
    for slot in value.iter_mut() {
        *slot = targets_float(words, what);
    }
    assert!(words.next().is_none(), "a {what} line has extra words");
    value
}

fn targets_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is a byte"))
        .collect()
}

fn targets_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frame and its run ─────────────────────────────────────────────────────

/// One stored part at the sections' start pose: a non-physical root — the pin's
/// oracle harness makes no physics actors, its `BasicScene` hands every part a
/// `BasicPhysicsPrim` whose position is a settable auto-property — and the running
/// LSL item the region start rezzes. `TARGETS_PHYSICS` is the bit that turns the
/// first half of that clause into a physical root, and
/// `the_four_calls_on_a_physical_part_read_the_stored_pose` is the run that
/// drives it.
fn targets_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(TARGETS_ROOT_UUID);
    part.group_position = TARGET_AT;
    part.rotation = ROT_IDENTITY;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(TARGETS_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// `PrimFlags.Physics` (`stored_scene.rs` 132, the bit `root_uses_physics` reads
/// through `root_flag_bit`), named here as the other frame replays name their own.
const TARGETS_PHYSICS: u32 = 1;

fn targets_frame() -> TerrainFrame {
    targets_frame_with(0)
}

/// The same frame with the root's `PrimFlags` set, for the run that needs a
/// physical root and nothing else changed.
fn targets_frame_with(flags: u32) -> TerrainFrame {
    let mut part = targets_part();
    part.flags = flags;
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// The root's local id — the id every registration, every pose read and every
/// state read in this row addresses.
fn targets_root(frame: &TerrainFrame) -> u32 {
    frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(TARGETS_ROOT_UUID))
        .expect("the stored scene holds no root for the uuid")
}

/// Move or turn the stored root between two checks — the replay's stand-in for the
/// pin's harness writing `part.GroupPosition` and `part.RotationOffset` by hand.
/// The write runs the production edit path, `apply_change` with the position and
/// rotation kinds, in the shape `keyframed_replay.rs`'s `move_part` runs it, so
/// the pose the walk reads is one the stored scene really holds and not one the
/// test typed into it. The kind is `0x01 | 0x02`; the two consts are private to
/// `object_change` and the store's own edit test names the position kind by its
/// literal too. The decision is a full edit and the scale rides untouched at the
/// identity.
///
/// The write is to the **part** and not the group: `SceneObjectGroup
/// .AbsolutePosition`'s setter (935-955) starts a crossing and returns without
/// setting when the pose is outside the region and no attachment check is full,
/// so a group write is a no-op the part write is not.
fn targets_move_part(frame: &TerrainFrame, root: u32, position: [f32; 3], rotation: [f32; 4]) {
    let change = crate::object_change::Change {
        kind: 0x01 | 0x02,
        position,
        rotation,
        scale: [1.0, 1.0, 1.0],
    };
    let decision = crate::object_change::EditDecision {
        can_edit: true,
        can_move: true,
        can_entry: true,
    };
    assert!(
        frame.objects.apply_change(root, change, decision).changed,
        "the edit did not move the root to {position:?} {rotation:?}"
    );
}

/// The region start of the replay item through the frame: the answer's says and
/// the sink's notes (D39, the production path — the same shape the keyframe and
/// scale replays' starts run).
fn start_targets_script(
    frame: &TerrainFrame,
    source: &str,
) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    start_targets_script_to_end(frame, source, true)
}

/// The same start with `to_end` standing for what the start's two completion
/// readouts are expected to say. `false` is for an entry that ends in `llSleep`:
/// the sleep parks the session on the thread's sleep heap, the start answers with
/// the entry handler unfinished, and the session stays parked until the scheduler
/// serves the wake — which is the state the post gate's two runs read the queue
/// in. A post cannot make a parked session runnable, it only marks it
/// (`Host::enqueue`, `crates/ferroan-scripting/src/thread.rs` 1385-1437), so
/// nothing drives between the walk and the read and the queue holds exactly what
/// the gate let through.
fn start_targets_script_to_end(
    frame: &TerrainFrame,
    source: &str,
    to_end: bool,
) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(TARGETS_ITEM),
        part_id: Uuid::from_u128(TARGETS_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            // The two completion readouts move together: `ran_state_entry` is the
            // entry handler's own completion and `finished` the whole sequence's,
            // so a sleep at the entry's end leaves both false and a run that ends
            // normally leaves both true. The entry still ran — the registrations
            // its says carry are what the compare below reads.
            assert_eq!(
                (ran_state_entry, finished),
                (to_end, to_end),
                "the region start's completion readouts are not what the run asked for"
            );
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    (says, rx)
}

/// The pump: freeze at the reading and drain, as the timer and time replays do. A
/// capped drain would leave a comparison resting on a half-run session, and a
/// session that is gone is a session the walk posted to nothing.
fn pump(thread: &ScriptThread, item: Uuid) {
    let report = thread
        .set_region_clock(Some(TARGETS_BASE_MS))
        .expect("the clock is frozen");
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread
            .session_state(item)
            .expect("the session reads")
            .is_some(),
        "the session is not held at the pump"
    );
}

/// The frame's script thread, after the start.
fn targets_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the frame answers")
        .expect("the frame's worker started no script thread")
}

/// Everything the sink carried, in order, as the said bytes: the batch the start
/// raised and then one batch per drive the checks made. The notes are read to the
/// quiet, so a run that said nothing more has finished, and every note is
/// checked — an event-trace note passes over, and a fault or a kill fails the run
/// by name rather than showing up as a missing say.
fn drain_says(rx: &mpsc::Receiver<RegionNote>, what: &str) -> Vec<Vec<u8>> {
    let mut says = Vec::new();
    let mut wait = TARGETS_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        wait = TARGETS_SETTLE;
        match note {
            RegionNote::Says(batch) => {
                for say in batch {
                    assert_eq!(
                        say.channel, 0,
                        "the {what} run said on channel {}",
                        say.channel
                    );
                    says.push(say.message);
                }
            }
            RegionNote::Ran(_) => {}
            RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
            RegionNote::Killed { message, .. } => panic!("the {what} run was killed: {message}"),
        }
    }
    says
}

/// One scene call on the frame's request channel — the bridge's own shape — and
/// the answer the frame's loop gave, for the rules the recording cannot carry
/// alone.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(TARGETS_WAIT)
        .expect("the frame did not answer")
}

fn target_call(func: i32, owner: SceneOwner) -> SceneCall {
    SceneCall {
        func,
        owner,
        session: SessionId::Item(Uuid::nil()),
        item: Some(Uuid::from_u128(TARGETS_ITEM)),
        args: SceneArgs::default(),
    }
}

/// One check and its drain.
fn rule_check(frame: &TerrainFrame, thread: &ScriptThread) {
    frame
        .target_walk(true, true)
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the walk ran");
    pump(thread, Uuid::from_u128(TARGETS_ITEM));
}

/// One check and no drain after it, for the run that reads the posted queue
/// rather than what the check made the script say. A pump would freeze the
/// clock and drain, and a drained session shows an empty queue whatever the
/// gate let through.
fn rule_walk(frame: &TerrainFrame) {
    frame
        .target_walk(true, true)
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the walk ran");
}

/// The held session's posted queue, front first, in the recording's own event
/// vocabulary (`TargetEvent::name`, `crates/ferroan-scripting/src/events.rs`
/// 937-944). This is the gate's only readout: an event it refuses never reaches
/// a drive, so no say, no completion and no event trace carries it, and an event
/// it lets through says nothing until the session runs.
fn rule_queue(thread: &ScriptThread) -> Vec<&'static str> {
    thread
        .session_state(Uuid::from_u128(TARGETS_ITEM))
        .expect("the session reads")
        .expect("the session is held")
        .queue
}

/// The two registries the root holds, read back through the frame's own state.
fn rule_registries(frame: &TerrainFrame, root: u32) -> (Vec<i32>, Vec<i32>) {
    frame
        .objects
        .targets_of(root)
        .expect("the frame holds no registries for the root")
        .handles()
}

/// The replay of one section: the frame, the seed from the recording's own first
/// handle, the held walk, the start, the recorded actions in order, and the state
/// read-back. Every compare names the section.
fn replay_section(name: &str) {
    let sections = targets_recording();
    let section = sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"));
    let frame = targets_frame();
    let root = targets_root(&frame);
    // The seed is the recording's own first handle less one: the pin's counter was
    // written back to 720000, the group the harness then created drew 720001 and
    // every allocation from there is recorded, so the handles this replay's
    // `llTarget` calls answer are the recording's literals — and every at line,
    // every state line and the entry's own reg line are compared against them.
    frame.seed_local_ids(
        u32::try_from(section.reg_handles[0] - 1).expect("a recorded handle is positive"),
    );
    // The automatic walk off before anything registers: `Scene.Update`'s call at
    // 1832 runs every frame with no rate gate, and a tick between the
    // registrations and the first hand raise would post events the recording does
    // not carry.
    frame
        .target_walk(true, false)
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the walk is held");
    let (says, rx) = start_targets_script(&frame, section.script);
    let thread = targets_thread(&frame);
    let item = Uuid::from_u128(TARGETS_ITEM);

    // The entry: the start's own answer against the recording's leading said
    // lines, and the sink's first batch against that answer.
    let rest: Vec<&Action> = section.actions.iter().collect();
    let mut cursor = 0;
    let mut entry = 0;
    while let Some(Action::Said(_)) = rest.get(cursor) {
        entry += 1;
        cursor += 1;
    }
    let recorded: Vec<&Vec<u8>> = section
        .actions
        .iter()
        .filter_map(|action| match action {
            Action::Said(bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(
        says.len(),
        entry,
        "the {name} section started with {} says, the recording holds {entry}",
        says.len()
    );
    for (want, say) in recorded.iter().zip(&says) {
        assert_eq!(
            &say.message,
            *want,
            "the {name} section's entry: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
    let initial = drain_says(&rx, name);
    assert_eq!(
        initial.len(),
        says.len(),
        "the {name} section's sink carried {} says, the start's answer {} of them",
        initial.len(),
        says.len()
    );
    for (a, b) in initial.iter().zip(&says) {
        assert_eq!(
            a, &b.message,
            "the {name} section's sink and answer disagree"
        );
    }

    let mut position = TARGET_AT;
    let mut rotation = ROT_IDENTITY;
    while cursor < rest.len() {
        match rest[cursor] {
            Action::Move(at) => {
                position = *at;
                targets_move_part(&frame, root, position, rotation);
                cursor += 1;
            }
            Action::Rotate(to) => {
                rotation = *to;
                targets_move_part(&frame, root, position, rotation);
                cursor += 1;
            }
            Action::Check => {
                // What the recording says this check answers, taken before the
                // drive so a mismatch names the check and not the whole run.
                cursor += 1;
                let mut want: Vec<Vec<u8>> = Vec::new();
                while let Some(Action::Said(bytes)) = rest.get(cursor) {
                    want.push(bytes.clone());
                    cursor += 1;
                }
                // The walk the pin's harness raised by hand, held still so the next
                // tick does not answer it again.
                frame
                    .target_walk(true, true)
                    .expect("the frame takes the request")
                    .blocking_wait()
                    .expect("the walk ran");
                pump(&thread, item);
                let got = drain_says(&rx, name);
                assert_eq!(
                    got.len(),
                    want.len(),
                    "one check of the {name} section said {} lines, the recording holds {}",
                    got.len(),
                    want.len()
                );
                for (a, b) in got.iter().zip(&want) {
                    assert_eq!(
                        a,
                        b,
                        "the {name} section: Ferroan says {:?}, the pin recorded {:?}",
                        String::from_utf8_lossy(a),
                        String::from_utf8_lossy(b)
                    );
                }
            }
            Action::Said(bytes) => panic!(
                "the {name} section says {:?} after the run's last check",
                String::from_utf8_lossy(bytes)
            ),
        }
    }

    // The state read-back: the two registries in the order the check enumerates
    // them — the pin's `Dictionary` slot order, which a freed slot reuses.
    let (pos, rot) = rule_registries(&frame, root);
    assert_eq!(
        pos, section.state.pos_handles,
        "the {name} section's position registry"
    );
    assert_eq!(
        rot, section.state.rot_handles,
        "the {name} section's rotation registry"
    );
}

#[test]
fn the_pos_section_matches_the_phlox_recording() {
    replay_section("pos");
}

#[test]
fn the_rot_section_matches_the_phlox_recording() {
    replay_section("rot");
}

#[test]
fn the_cap_section_matches_the_phlox_recording() {
    replay_section("cap");
}

#[test]
fn the_slot_section_matches_the_phlox_recording() {
    replay_section("slot");
}

#[test]
fn the_extreme_section_matches_the_phlox_recording() {
    replay_section("extreme");
}

// ── The rules beside the recording ────────────────────────────────────────────
//
// Each of these runs the full path — a started script's own calls through the
// bridge, the frame's walk, the pump and the sink — and each is a wrong
// implementation's fingerprint: the compare holds the pin's rule at the exact
// value, so an implementation one comparison off fails by name where the
// recording's byte compare would fail somewhere else. The scripts' says carry
// handles and markers only; the exact float text is the recording's job, and these
// compares read integers.

/// The handlers every rule script carries: the two `at` says name the handle and
/// the two `not at` says are the markers. Bare names inside the `default` state,
/// the way the pin's grammar takes them — `LSL.g4`'s eventDef is `ID LPAREN
/// paramList? RPAREN funcBlock`, no `event` keyword, and a state block holds only
/// event definitions, so a handler outside the state or under `event` is a syntax
/// error and the script never loads.
const RULE_HANDLERS: &str = "    at_target(integer tnum, vector targetpos, vector ourpos)\n    {\n        llSay(0, \"at \" + (string)tnum);\n    }\n    not_at_target()\n    {\n        llSay(0, \"notat\");\n    }\n    at_rot_target(integer thandle, rotation targetrot, rotation ourrot)\n    {\n        llSay(0, \"atrot \" + (string)thandle);\n    }\n    not_at_rot_target()\n    {\n        llSay(0, \"notatrot\");\n    }\n";

/// The position kind's reach handler alone: the subset that makes the gate read
/// the event's own bit and not "this script has a target handler".
const RULE_AT_TARGET: &str = "    at_target(integer tnum, vector targetpos, vector ourpos)\n    {\n        llSay(0, \"at \" + (string)tnum);\n    }\n";

/// One rule script: the `default` state, its four handlers, then the entry the
/// rule acts on in `state_entry`.
fn rule_script(entry: &str) -> String {
    rule_script_with(RULE_HANDLERS, entry)
}

/// The same shape with the handlers the run names instead of all four, so a
/// session can declare a subset and the gate reads the event's own bit and not
/// "a target handler".
fn rule_script_with(handlers: &str, entry: &str) -> String {
    let mut source = String::from("default\n{\n");
    source.push_str(handlers);
    source.push_str("    state_entry()\n    {\n");
    source.push_str(entry);
    source.push_str("    }\n}\n");
    source
}

/// A rule run's start: the frame with the walk held and the counter seeded at the
/// pin's own literal, the script started, and the frame's thread handle. The
/// entry's says come back for the compares.
fn start_rule(
    source: &str,
) -> (
    TerrainFrame,
    u32,
    Vec<HostSay>,
    mpsc::Receiver<RegionNote>,
    Arc<ScriptThread>,
) {
    start_rule_to_end(source, true)
}

/// The same start with `to_end` standing for what the start's two completion
/// readouts are expected to say. `false` leaves the session parked on the thread's
/// sleep heap, which is the state the post gate's two runs read the posted queue
/// in: a post to a parked session marks it and does not make it runnable
/// (`Host::enqueue`, `crates/ferroan-scripting/src/thread.rs` 1385-1437), so
/// nothing drives between the walk and the read and the queue holds exactly what
/// the gate let through.
fn start_rule_to_end(
    source: &str,
    to_end: bool,
) -> (
    TerrainFrame,
    u32,
    Vec<HostSay>,
    mpsc::Receiver<RegionNote>,
    Arc<ScriptThread>,
) {
    start_rule_to_end_on(targets_frame(), source, to_end)
}

/// The same start on a frame the caller built, for the run whose root differs
/// from every other's in one stored fact and in nothing else.
fn start_rule_to_end_on(
    frame: TerrainFrame,
    source: &str,
    to_end: bool,
) -> (
    TerrainFrame,
    u32,
    Vec<HostSay>,
    mpsc::Receiver<RegionNote>,
    Arc<ScriptThread>,
) {
    let root = targets_root(&frame);
    frame.seed_local_ids(720000);
    frame
        .target_walk(true, false)
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the walk is held");
    let (says, rx) = start_targets_script_to_end(&frame, source, to_end);
    let thread = targets_thread(&frame);
    // The start's own batch rides the sink as well as the outcome, so a run's
    // first check would read it back as the check's answer. Drained here, and
    // checked against the outcome, which is the same two-way reading the five
    // recording sections run.
    let drained = drain_says(&rx, "the rule's start");
    assert_eq!(
        drained.len(),
        says.len(),
        "the rule's start said {} lines and its sink carried {}",
        says.len(),
        drained.len()
    );
    for (want, got) in says.iter().zip(&drained) {
        assert_eq!(
            got, &want.message,
            "the rule's start and its sink disagree on a line"
        );
    }
    (frame, root, says, rx, thread)
}

/// The handles the entry's `reg` line answered, in order.
fn rule_handles(says: &[HostSay]) -> Vec<i32> {
    assert!(
        !says.is_empty(),
        "the rule script said nothing at its start"
    );
    let text = String::from_utf8_lossy(&says[0].message);
    let mut fields = text.split(' ');
    assert_eq!(
        fields.next(),
        Some("reg"),
        "the rule's first line is not a reg line: {text}"
    );
    fields
        .map(|field| {
            field.parse().unwrap_or_else(|error| {
                panic!("the reg line's handle is not a number: {field}: {error}")
            })
        })
        .collect()
}

/// The position target at exactly its range is reached: the part sits one metre
/// from the target and the registration's range is one metre, so the squared
/// distance equals the squared tolerance — the pin's comparison is `<=` (6401) and
/// the event fires. A strict comparison answers nothing and this wait times out.
#[test]
fn a_target_at_exactly_its_range_is_reached() {
    let source = rule_script(
        "        integer h = llTarget(<101.0,100.0,20.0>, 1.0);\n\
         llSay(0, \"reg \" + (string)h);\n",
    );
    let (frame, _root, says, rx, thread) = start_rule(&source);
    let handles = rule_handles(&says);
    assert_eq!(
        handles,
        vec![720001],
        "the seeded counter did not answer 720001"
    );
    rule_check(&frame, &thread);
    let got = drain_says(&rx, "the boundary run");
    assert_eq!(
        got,
        vec![format!("at {}", handles[0]).into_bytes()],
        "the boundary target did not answer its at_target with its own handle"
    );
}

/// The miss says once per check and again the next check: two missed targets of
/// one script answer one `not_at_target` (the pin's per-check `HashSet`, 6395 and
/// 6427), and a second check answers another, because the set is local to one
/// check and there is no memory between them. A per-target mutant says two; a
/// transition-only mutant says none the second time.
#[test]
fn a_miss_says_not_at_once_per_check_and_fires_again() {
    let source = rule_script(
        "        integer a = llTarget(<110.0,100.0,20.0>, 1.0);\n\
         integer b = llTarget(<120.0,100.0,20.0>, 1.0);\n\
         llSay(0, \"reg \" + (string)a + \" \" + (string)b);\n",
    );
    let (frame, _root, says, rx, thread) = start_rule(&source);
    let handles = rule_handles(&says);
    assert_eq!(handles.len(), 2, "the entry registered two targets");
    rule_check(&frame, &thread);
    let first = drain_says(&rx, "the first miss");
    assert_eq!(
        first,
        vec![b"notat".to_vec()],
        "two misses of one script said more than one not_at_target"
    );
    rule_check(&frame, &thread);
    let second = drain_says(&rx, "the second miss");
    assert_eq!(
        second,
        vec![b"notat".to_vec()],
        "the second check's miss said no not_at_target"
    );
}

/// A reach cancels the miss the same script made earlier in one check, and the
/// check still answers every reach: the pin's `notatTargets` is a `HashSet<UUID>`
/// keyed by the script (6395) and every reach removes the script's entry (6405),
/// so a miss between two reaches says nothing while the `at` list — a `List`, one
/// entry per reached waypoint (6394) — answers both. This is the recording's `pos`
/// first check with the fourth waypoint's removal left out: a miss, a reach at the
/// inclusive boundary and a reach. A per-target mutant answers the miss too, and a
/// miss-before-reach mutant answers it in the other order.
#[test]
fn a_reach_cancels_the_miss_of_the_same_script_in_one_check() {
    let source = rule_script(
        "        integer a = llTarget(<102.0,100.0,20.0>, 1.0);\n\
         integer b = llTarget(<101.0,100.0,20.0>, 1.0);\n\
         integer c = llTarget(<100.0,100.0,20.0>, 2.0);\n\
         llSay(0, \"reg \" + (string)a + \" \" + (string)b + \" \" + (string)c);\n",
    );
    let (frame, _root, says, rx, thread) = start_rule(&source);
    let handles = rule_handles(&says);
    assert_eq!(handles.len(), 3, "the entry registered three targets");
    rule_check(&frame, &thread);
    let got = drain_says(&rx, "the cancelling run");
    assert_eq!(
        got,
        vec![
            format!("at {}", handles[1]).into_bytes(),
            format!("at {}", handles[2]).into_bytes(),
        ],
        "the miss said a not_at_target, or the two reaches did not both answer"
    );
}

/// The cap evicts the oldest registration from the shared handle list: nine
/// registrations of one script, all at the part's place and all reached, leave
/// eight. The evicted first one is silent and absent from the registry, and the
/// at-lines answer the other eight. A no-cap mutant answers nine; a
/// newest-eviction mutant drops the ninth handle instead of the first.
///
/// The at-lines are compared in the order the registry enumerates them, read here
/// before the check, so this proves the eviction and that the check follows the
/// registry; the enumeration order itself is the recording's `slot` and `cap`
/// sections' job.
#[test]
fn the_cap_evicts_the_oldest_registration() {
    let mut entry = String::new();
    for index in 0..9 {
        entry.push_str(&format!(
            "        integer h{index} = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        ));
    }
    entry.push_str("        llSay(0, \"reg \"");
    for index in 0..9 {
        if index > 0 {
            entry.push_str(" + \" \"");
        }
        entry.push_str(&format!(" + (string)h{index}"));
    }
    entry.push_str(");\n");
    let (frame, root, says, rx, thread) = start_rule(&rule_script(&entry));
    let handles = rule_handles(&says);
    assert_eq!(handles.len(), 9, "the entry registered nine targets");
    let (before, rot_before) = rule_registries(&frame, root);
    // The cap is shared by both registries and the ninth registration is what
    // reaches it, so the registry read here already carries eight: the ninth saw
    // `handles.Count >= 8` (6331) and evicted the oldest handle out of the list
    // and out of the registry (6333-6336) before adding itself. Which handle that
    // is, and that the survivor set is the entry's second through ninth, is
    // proved below by the sorted compare; here only the count, because a
    // no-cap mutant holds nine and an eviction mutant holds a different eight.
    assert_eq!(
        before.len(),
        8,
        "the registry held {} waypoints, not the eight a shared cap of eight leaves",
        before.len()
    );
    assert!(
        rot_before.is_empty(),
        "the capped run registered no rotation waypoint"
    );
    rule_check(&frame, &thread);
    let got = drain_says(&rx, "the capped run");
    // Every survivor answers, in the order the registry enumerates them; the
    // evicted first handle is silent, which the sorted compare below and the
    // absence of its line here both witness.
    let want: Vec<Vec<u8>> = before
        .iter()
        .map(|handle| format!("at {handle}").into_bytes())
        .collect();
    assert_eq!(
        got.len(),
        8,
        "the capped run said {} lines, not the eight survivors'",
        got.len()
    );
    for (a, b) in got.iter().zip(&want) {
        assert_eq!(
            a, b,
            "the capped run did not answer the survivors in the registry's order"
        );
    }
    let (pos, rot) = rule_registries(&frame, root);
    assert!(rot.is_empty(), "the capped run left a rotation waypoint");
    let mut survivors = pos.clone();
    survivors.sort_unstable();
    let mut want: Vec<i32> = handles[1..].to_vec();
    want.sort_unstable();
    assert_eq!(
        survivors, want,
        "the registry after the cap is not the eight survivors of the nine"
    );
}

/// The two kinds answer a negative tolerance in opposite directions, and that is
/// the row's sharpest divergence: the position kind stores its tolerance
/// **squared** (6322), so `llTarget(p, -2.0)` stores 4.0 and a target one metre
/// away is reached, while the rotation kind stores its own **raw** in radians
/// (6270) and `angle <= -2.0` is false at every pose, so a waypoint the part
/// already faces is missed. An implementation that squared the rotation kind
/// answers the at-line here; one that left the position kind raw answers the
/// not-at. The recording's `extreme` section witnesses both in one check.
#[test]
fn a_negative_tolerance_reaches_in_one_kind_and_never_in_the_other() {
    let source = rule_script(
        "        integer a = llTarget(<101.0,100.0,20.0>, -2.0);\n\
         integer b = llRotTarget(<0.0,0.0,0.0,1.0>, -2.0);\n\
         llSay(0, \"reg \" + (string)a + \" \" + (string)b);\n",
    );
    let (frame, _root, says, rx, thread) = start_rule(&source);
    let handles = rule_handles(&says);
    assert_eq!(handles.len(), 2, "the entry registered both kinds");
    rule_check(&frame, &thread);
    let got = drain_says(&rx, "the tolerance run");
    assert_eq!(
        got,
        vec![
            format!("at {}", handles[0]).into_bytes(),
            b"notatrot".to_vec(),
        ],
        "the two kinds did not answer a negative tolerance in opposite directions"
    );
}

/// The gone part answers the pin's null host: `llTarget` and `llRotTarget` return
/// −1 off a group the bridge cannot resolve (11178, 11192), before any lock, and
/// the two removes answer void without running — the direct-call shape for the
/// row's own four guards.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let frame = targets_frame();
    let gone = SceneOwner::Part(Uuid::from_u128(0x4660_DEAD));
    assert_eq!(
        scene_call_answer(&frame, target_call(SCENE_TARGET, gone)),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "the gone part's llTarget is not the pin's -1"
    );
    assert_eq!(
        scene_call_answer(&frame, target_call(SCENE_ROT_TARGET, gone)),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "the gone part's llRotTarget is not the pin's -1"
    );
    for func in [SCENE_TARGET_REMOVE, SCENE_ROT_TARGET_REMOVE] {
        // Both removes read their handle before they resolve the part, so the
        // call carries one: the pin's own body takes `number` as a parameter the
        // VM has already parsed, and a call without it is the shape the
        // generated arm's count check cannot produce.
        let call = SceneCall {
            args: SceneArgs {
                ints: vec![720001],
                ..SceneArgs::default()
            },
            ..target_call(func, gone)
        };
        assert_eq!(
            scene_call_answer(&frame, call),
            SceneAnswer::Value(SceneValue::Void),
            "the gone part's {func} is not the pin's void"
        );
    }
}

/// The entry both gate runs share: a position target one metre from the part at
/// its own one-metre range, which the check reaches, and a rotation target a
/// half turn off the part's identity with a tolerance of 0.1, which the check
/// misses (`rotation_angle` answers π for a dot of 0 and π is not past π, so the
/// wrap does not fire and π is not `<= 0.1`). Both kinds and both routes are
/// therefore candidates, and the only thing that decides whether either is
/// posted is the script's own handler mask. The entry ends in a sleep, which is
/// what parks the session for the read below.
const GATE_ENTRY: &str = "        integer h = llTarget(<101.0,100.0,20.0>, 1.0);\n\
     integer r = llRotTarget(<0.0,0.0,1.0,0.0>, 0.1);\n\
     llSay(0, \"reg \" + (string)h + \" \" + (string)r);\n\
     llSleep(60.0);\n";

/// The gate sits at the post and not at the delivery, and this is the run that
/// shows it. The script declares none of the four handlers, registers a target
/// the check reaches and one the check misses, and the walk queues neither. The
/// pin reaches the same answer one level up, on the object's aggregated
/// `m_scriptListens_atTarget` and its three siblings (`SceneObjectGroup.cs`
/// 578-581, built at 3076-3129 and tested at 6392 and 6434), which gate a kind
/// no script on the object listens for before the check computes it at all;
/// Ferroan has no aggregate this turn, so the session's own bit stands in for it
/// where the post is queued (`executor.rs` 1479-1503). Deleting that clause
/// queues both events here. That is the difference the gate exists to keep out
/// of the queue: the walk runs every frame, so a script with a target and no
/// handler would otherwise fill its posted queue with events it cannot take and
/// refuse the real ones behind them, and the drive would drop both at its own
/// `getEventHandlers` test (`executor.cpp` 13471-13475) having spent a timeslice
/// on each.
#[test]
fn a_script_declaring_no_target_handler_takes_no_post() {
    let source = rule_script_with("", GATE_ENTRY);
    let (frame, _root, says, _rx, thread) = start_rule_to_end(&source, false);
    let handles = rule_handles(&says);
    assert_eq!(
        handles,
        vec![720001, 720002],
        "the seeded counter did not answer 720001 and 720002"
    );
    rule_walk(&frame);
    let queued = rule_queue(&thread);
    assert!(
        queued.is_empty(),
        "the walk queued {queued:?} for a script declaring no target handler"
    );
}

/// The gate reads the event's own bit and not "this script has a target
/// handler". This one declares `at_target` alone and runs the same entry, so the
/// queue holds the reach the script can take and not the miss it cannot. The
/// queued `AT_TARGET` is the positive control: a gate that refused everything,
/// or a check that computed nothing, answers an empty queue and passes the run
/// above and fails here. An off-by-one in the `1 << (index - 1)` maths reddens
/// this one from either side — refusing `at_target` empties the queue, admitting
/// `not_at_rot_target` puts a second name in it.
#[test]
fn a_handler_for_one_kind_takes_that_kind_and_leaves_the_other_out() {
    let source = rule_script_with(RULE_AT_TARGET, GATE_ENTRY);
    let (frame, _root, says, _rx, thread) = start_rule_to_end(&source, false);
    let handles = rule_handles(&says);
    assert_eq!(
        handles,
        vec![720001, 720002],
        "the seeded counter did not answer 720001 and 720002"
    );
    rule_walk(&frame);
    assert_eq!(
        rule_queue(&thread),
        vec!["AT_TARGET"],
        "the walk did not queue the one event the script declares"
    );
}

/// How many times the walk's non-finite refusal has been reported, read off the
/// counter `ferroan_diag` keeps for the id. The counter moves even when the log
/// line is suppressed, which is the minute's second and later hits, so this is a
/// count of refusals and not of log lines.
fn nonfinite_post_drops() -> u64 {
    let prefix =
        "ferroan_limit_hits_total{limit=\"script.targets-nonfinite-post\",action=\"drop\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The bound the walk reports when the check reaches a waypoint whose target
/// holds a non-finite component (Q466, `script.targets-nonfinite-post`). The pin
/// serves that event: `inf <= inf` is true at `SceneObjectGroup.cs` 6401, so the
/// check reaches the waypoint and the reach posts the pair the registry holds,
/// non-finite and all. Ferroan turns the post away at
/// [`ferroan_scripting::ScriptThread::post_target`], because the head carries the
/// pair into the engine's vector and rotation pushes, and reports the turning
/// away through the bound rather than logging it at the walk — the walk runs
/// every frame and a line per frame per target would be unbounded and would
/// carry no id.
///
/// The infinite waypoint goes into the store directly and the finite one through
/// the script's own `llTarget`, because the front end's literal table was not
/// proved to carry an infinity and the bound is the walk's and not the bridge's.
/// The two together are the discriminator: a check that computed nothing answers
/// an empty queue and no counter, and one that served the infinite pair answers
/// two queued events and no counter.
#[test]
fn an_infinite_waypoint_is_refused_at_the_post_and_reported() {
    // The lock, as this crate's other bound tests take it
    // (`estate_floater.rs` 619): `ferroan_limit_hits_total` is process-global,
    // cargo runs one binary's tests in parallel, so the equality below is only
    // this test's while the lock is held. The id has one raiser,
    // `report_nonfinite_post` (`frame/scene_targets.rs` 154) at the walk's
    // refused post (402), and this is the one test that reaches it: the
    // infinity below is the only non-finite value any frame test puts in a
    // store, and `targets.rs`'s NaN cases exercise the registries directly
    // and never reach `post_target`; without the lock a second raiser would
    // redden this on one run and green it on the next.
    let _limits = crate::parcels::limits_lock();
    let source = rule_script_with(
        RULE_AT_TARGET,
        "        integer h = llTarget(<101.0,100.0,20.0>, 1.0);\n\
         llSay(0, \"reg \" + (string)h);\n\
         llSleep(60.0);\n",
    );
    let (frame, root, says, _rx, thread) = start_rule_to_end(&source, false);
    assert_eq!(
        rule_handles(&says),
        vec![720001],
        "the seeded counter did not answer 720001"
    );

    let before = nonfinite_post_drops();
    // The store squares the tolerance as `llTarget` does (6322), so the range
    // goes in raw and both the squared distance and the squared tolerance are
    // infinite and the pin's `<=` answers true. The handle is past the one the
    // script holds and inside the eight-per-script cap.
    frame.objects.register_pos_target(
        root,
        Uuid::from_u128(TARGETS_ITEM),
        [f32::INFINITY, 0.0, 0.0],
        f32::INFINITY,
        720009,
    );
    rule_walk(&frame);

    assert_eq!(
        nonfinite_post_drops(),
        before + 1,
        "the walk did not report the refused non-finite post"
    );
    assert_eq!(
        rule_queue(&thread),
        vec!["AT_TARGET"],
        "the queue did not hold the finite reach and only it"
    );
}

/// How many times the walk has reported a post the script thread could not
/// take, read off the counter `ferroan_diag` keeps for the id. The shape is
/// [`nonfinite_post_drops`]'s and so is the reason for it: the counter moves on
/// every hit and the log line moves only on the minute's first, so this counts
/// losses and not lines.
fn undelivered_post_drops() -> u64 {
    let prefix =
        "ferroan_limit_hits_total{limit=\"script.targets-undelivered-post\",action=\"drop\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The lines the diag ring holds for one id, in the order they were written.
/// The ring is the `# recent events` half of `ferroan_diag::render`, and a line
/// in it is a line the minute's bucket let through: the rest of the minute's
/// hits are counted and not written.
fn limit_ring_lines(id: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut events = false;
    for line in ferroan_diag::render().lines() {
        if line == "# recent events" {
            events = true;
        } else if events && line.starts_with(&format!("limit {id} ")) {
            lines.push(line.to_owned());
        }
    }
    lines
}

/// The bound the walk reports when a post reaches a script thread whose command
/// channel is gone (Q466, `script.targets-undelivered-post`), and the reason
/// that bound is not a line. The pin loses this event in silence: the reach goes
/// out through `EventManager.TriggerAtTargetEvent` into
/// `PhloxEngine.OnScriptAtTargetEvent`, which discards `PostScriptEvent`'s
/// `bool` — false once the engine's scheduler is null (`PhloxEngine.cs` 1779) —
/// so no line, no counter and no retry marks the loss. Ferroan cannot queue the
/// post at all in the state the pin is in, and the state it reaches is the
/// region's script worker being gone while the frame keeps ticking: the walk is
/// `Scene.Update`'s call at 1832, with no `Frame % n` gate, and nothing empties
/// the scene's handle when the worker exits. A line per frame per hit would
/// therefore write for as long as the region stands, unbounded and carrying no
/// id, for a loss the pin does not even report.
///
/// The worker is stopped through the frame's own test seam and not faked, so
/// what the walk meets is the `ScheduleError::Closed` a disconnected channel
/// really answers. Three walks are three frames of the production loop and three
/// losses: the registries are read and not drained, so every walk reaches the
/// same waypoint and posts to the same gone channel.
#[test]
fn a_gone_script_thread_loses_its_posts_under_one_bound() {
    // The lock, for the reason the non-finite run's comment gives: the counter
    // is process-global, cargo runs one binary's tests in parallel, and this is
    // the one test that reaches the id.
    let _limits = crate::parcels::limits_lock();
    let source = rule_script_with(
        RULE_AT_TARGET,
        "        integer h = llTarget(<101.0,100.0,20.0>, 1.0);\n\
         llSay(0, \"reg \" + (string)h);\n\
         llSleep(60.0);\n",
    );
    let (frame, _root, says, _rx, thread) = start_rule_to_end(&source, false);
    assert_eq!(
        rule_handles(&says),
        vec![720001],
        "the seeded counter did not answer 720001"
    );
    // The stop reaches the thread through an `Arc` and needs that `Arc` to be
    // the scene's alone, so the run's own handle goes here and the seam retires
    // the reporter's timer, the other strong count.
    drop(thread);
    assert!(
        frame
            .stop_script_thread()
            .expect("the frame takes the request")
            .blocking_wait()
            .expect("the frame answers"),
        "the frame could not retire the script thread, so the walks below would \
         post to a live one and report nothing"
    );

    let before = undelivered_post_drops();
    let ring_before = limit_ring_lines("script.targets-undelivered-post").len();
    for _ in 0..3 {
        rule_walk(&frame);
    }

    assert_eq!(
        undelivered_post_drops(),
        before + 3,
        "the walk did not report every post the gone thread refused"
    );
    let ring = limit_ring_lines("script.targets-undelivered-post");
    assert!(
        ring.len() > ring_before,
        "the bound left no line in the diag ring"
    );
    assert!(
        ring.last()
            .is_some_and(|line| line.contains("configured=0 observed=1")
                && line.contains("route=target-walk")),
        "the ring's line does not carry the zero bound and the walk as its route"
    );
    // The ring's line count is not compared against the three hits on purpose.
    // The minute's bucket is the wall clock's, so a run that straddles a
    // boundary writes a second line carrying `suppressed=` — the bucket working,
    // not the walk leaking — and an exact compare would be a flake on a loaded
    // box. The suppression itself is witnessed where the bucket lives, in
    // `ferroan-diag`'s own `a_later_interval_reports_the_suppressed_count`,
    // which moves the slot's last log back a whole interval instead of waiting
    // one out.
}

/// The four calls on a **physical** root, and the walk that root answers from
/// (Q466, the row's "each call on a physical and a non-physical prim" clause).
///
/// This run and every rule run above are the same script on two frames differing
/// in one stored fact: the root's `PrimFlags`. On the pin the fact is not inert.
/// A root holding a physics actor takes its rotation from the actor and not from
/// the stored part — `SceneObjectPart.RotationOffset`'s getter reads `actor
/// .Orientation` when `PhysActor != null && _parentID == 0` and the shape is not
/// a script-controlled one (`SceneObjectPart.cs` 1004-1008) — so the pin's
/// `m_rootPart.RotationOffset` at `CheckAtTargets` 6438 answers something a
/// stored rotation does not. `StoredScene::part_pose_of` has no physics branch,
/// and this is the evidence of that: the flag changes nothing, the two registers
/// answer the seeded handles on both kinds, the two removes answer the pin's
/// void and take their registrations, and the check reaches and misses from the
/// stored pose.
///
/// The rotation target is what makes the pose load-bearing. `<0,0,1,0>` against
/// the stored identity is a quarter turn: the dot is 0, `2 * acos(0)` is π, π is
/// not greater than π and is not below a 0.1 radian tolerance, so the kind
/// misses. A walk that read the rotation off anything but the stored part — an
/// actor's, or a zeroed one — answers a different queue.
///
/// The two removes are load-bearing and not decoration. `<500,500,500>` misses
/// and would post `NOT_AT_TARGET`; `<0,0,0,1>` **is** the stored rotation, would
/// reach, and a reach by the same script cancels that script's miss
/// (`crate::targets::check`'s `notat.retain`, the pin's `HashSet<UUID>
/// notatTargets` at 6395). Leaving `y` in would therefore empty the queue of its
/// `NOT_AT_ROT_TARGET` and leaving `x` in would add a third event, so the
/// assertion is on the exact queue and both removes have to have run.
///
/// What the run does not carry is the pin's own answer for a root its harness
/// gave an actor. The recording set cannot: a physical section in
/// `tools/script-oracle/Sets/Targets.cs` needs a recorder stub for the actor and
/// a regeneration of every set, and that deferral is recorded at
/// `docs/decisions/D-Q466-targets-physical-recording-deferred.md` rather than
/// claimed here.
#[test]
fn the_four_calls_on_a_physical_part_read_the_stored_pose() {
    let source = rule_script_with(
        RULE_HANDLERS,
        "        integer h = llTarget(<101.0,100.0,20.0>, 1.0);\n\
         integer r = llRotTarget(<0.0,0.0,1.0,0.0>, 0.1);\n\
         integer x = llTarget(<500.0,500.0,500.0>, 1.0);\n\
         integer y = llRotTarget(<0.0,0.0,0.0,1.0>, 0.1);\n\
         llSay(0, \"reg \" + (string)h + \" \" + (string)r);\n\
         llTargetRemove(x);\n\
         llRotTargetRemove(y);\n\
         llSay(0, \"removed\");\n\
         llSleep(60.0);\n",
    );
    // The two-way reading of the start — its says against what the sink carried —
    // is the helper's, and `to_end` false parks the session so the queue read
    // below holds exactly what the post gate let through.
    let (frame, root, says, _rx, thread) =
        start_rule_to_end_on(targets_frame_with(TARGETS_PHYSICS), &source, false);
    assert_eq!(
        rule_handles(&says),
        vec![720001, 720002],
        "the physics-flagged root did not answer the seeded handles"
    );
    assert_eq!(
        rule_registries(&frame, root),
        (vec![720001], vec![720002]),
        "the physics-flagged root's two removes did not take the two extra registrations"
    );
    rule_walk(&frame);
    assert_eq!(
        rule_queue(&thread),
        vec!["AT_TARGET", "NOT_AT_ROT_TARGET"],
        "the physics-flagged root's walk did not answer from the stored pose"
    );
}

/// The tick's own call to the walk, and the one wiring change no run above would
/// catch. Every run above raises the walk through [`TerrainFrame::target_walk`],
/// which holds the automatic walk off for the rest of that frame's life, so
/// deleting `scene.check_targets()` from `frame/run.rs`'s `tick` (711) leaves all
/// of them green: none of them drives the loop that contains the call. This one
/// clears the hold and lets the frame thread's own heartbeats raise the walk, so
/// the post arrives through the production path and not through the replay seam.
/// The shape is the one `the_heartbeat_flushes_a_pending_land_write` uses for the
/// same reason — a timed loop the poll keeps watching, with a sleep between polls
/// so a loaded box cannot starve either thread.
///
/// The assertion is that the queue holds `AT_TARGET` and not that it holds
/// exactly one. Once the hold is clear the pin's own behaviour — `CheckAtTargets`
/// at `Scene.cs` 1832, every frame, with no deduplication on the four events —
/// makes the walk queue the reach again on the next heartbeat, and the session is
/// parked in `llSleep` so a post marks it and does not wake it (`Host::enqueue`,
/// `crates/ferroan-scripting/src/thread.rs` 1385-1437). A run that asserted one
/// event would be racing the loop for the second heartbeat. Deleting the tick's
/// call empties the queue and reddens this; so does a hold that was never
/// cleared, which is what the assertion before the request checks.
#[test]
fn the_frames_own_tick_raises_the_walk() {
    let source = rule_script_with(RULE_AT_TARGET, GATE_ENTRY);
    let (frame, _root, says, _rx, thread) = start_rule_to_end(&source, false);
    assert_eq!(
        rule_handles(&says),
        vec![720001, 720002],
        "the seeded counter did not answer 720001 and 720002"
    );
    assert!(
        rule_queue(&thread).is_empty(),
        "the held walk queued something before the hold was cleared"
    );
    // The flag says what the *next* tick does (`frame.rs` 10850-10856), so this
    // request is what puts the production call back on the path; `run` false
    // raises nothing by hand, and the walk the assertion waits for is the loop's.
    frame
        .target_walk(false, false)
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the hold is cleared");
    let before = frame
        .frames()
        .expect("the loop answers")
        .blocking_wait()
        .expect("the count reads");
    let mut seen = Vec::new();
    for _ in 0..600 {
        seen = rule_queue(&thread);
        if !seen.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let after = frame
        .frames()
        .expect("the loop answers")
        .blocking_wait()
        .expect("the count reads");
    assert!(
        seen.contains(&"AT_TARGET"),
        "the frame thread's own tick raised no walk in {} frames: the queue held {seen:?}",
        after.saturating_sub(before)
    );
}
