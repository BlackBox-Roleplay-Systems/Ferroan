// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q932 (P4.20d3d): the recorded `case collision-raise` probes replayed through
//! the frame with physics on, from the contact to the line the script says.
//!
//! The recording is `fixtures/jolt-file/collision/replay.txt`'s
//! `case collision-raise`, written by `tools/jolt-config-oracle/CollisionOracle.cs`
//! at Pin9 and carrying sixteen probes of `SceneObjectPart.PhysicsCollision`
//! (2982-3129) and the `SendCollisionEvent` (2937-2961) it calls. Each probe
//! builds one struck part, a set of partners and a list of updates; each update
//! names the ids the pin's own lookup was asked about and records what the
//! region's `EventManager` was handed. This file rebuilds each probe as a scene
//! the store admits, starts a real script on the struck part and on its root,
//! drives the deliveries through `TerrainFrame::collision_sound` — the door a
//! running region's physics worker posts to, so the frame answers with the
//! worker attached and not with `None` — and compares the lines the scripts say
//! with the `craise` rows, in the order the recording's own `seq` column states.
//!
//! Three columns carry the evidence, and none of them is inferred from a line
//! that is absent:
//!
//! - `craise`'s `kind` is the sink's own name for the event, so start,
//!   collision and end are told apart by one recording and not by three tests
//!   that each expect one;
//! - `cstrike`'s `resolving` is the pin's `GetSceneObjectPart` (2913) and
//!   `GetScenePresence` (2921) applied to the update's ids, and this file
//!   re-answers the same question of the store and compares;
//! - `cstate` is `m_lastColliders` and `m_lastLandCollide` read back off the
//!   part after the update, which is what the *next* update's lists are built
//!   from — so `collision` over the previous frame's list is witnessed by the
//!   state the frame committed and not only by the keys a script said.
//!
//! **The mask is not a column the frame reads.** The `crase` and `cpart` rows
//! carry the pin's `AggregatedScriptEvents`, and the correspondence Ferroan
//! keeps is name to name: a probe whose mask carries `collision_start` gets a
//! script that declares `collision_start`, and the thread answers the question
//! from the script's own subscription (D256). The two numberings are different
//! and must not be mixed — the pin's `scriptEvents` has `collision` 16,
//! `collision_end` 32 and `collision_start` 64, while `ObjectEvent::index`
//! puts the same three at 6, 7 and 8 — so this file reads the `flag` legend
//! rows off the recording and asserts their union rather than hard-coding
//! either set.
//!
//! One probe needs the store to change under it. `empty-update-after-removal`
//! takes a partner out of the scene graph between two updates, and the
//! recording's `cremove` row says which and after which; the replay retires the
//! group through the door a deleted avatar or a `llDie` part goes out of
//! (`StoredScene::remove_group`) and then asserts the part is gone, so the zero
//! detect count at the second update is stated and not assumed.
//!
//! What no probe here carries is an **avatar** as a collider. 2919-2927's
//! presence branch is a different builder from 2914-2918's part branch, and the
//! recording cannot reach it: `CreateDetObject(ScenePresence)` (2864-2884) reads
//! `av.ControllingClient.Name` and `.ActiveGroupId` at 2870 and 2876, and the
//! oracle's `NewPresence` builds no `ControllingClient` — it says so at the
//! health field it sets to keep `ApplyDamage` from reaching that far. The raise
//! is the same code over the same route either way, so what is missing is a
//! collider's detect record and not this row's subject; the gap is named in
//! `docs/found/Q932.md`.

use super::*;
use ferroan_scripting::{RanEvent, RegionNote};
use std::sync::mpsc;
use std::time::Duration;
use uuid::Uuid;

const FIXTURE: &str = include_str!("../../../../../fixtures/jolt-file/collision/replay.txt");

/// The longest the test waits for a sink note or a frame answer, as the three
/// collision replays beside this one wait.
const CR_WAIT: Duration = Duration::from_secs(60);

/// The quiet window after the expected lines: a probe that should be silent is
/// proved silent and not merely unchecked.
const CR_QUIET: Duration = Duration::from_secs(2);

/// The frozen clock's base, as the frame's other script replays freeze it.
const CR_BASE_MS: u64 = 5_000;

/// Where every part stands. The recording gives one position for all of them
/// and the raises read no geometry, so a shared place costs nothing and keeps
/// the rig's own numbers out of the comparison.
const CR_PRIM_AT: [f32; 3] = [128.0, 128.0, 100.0];

/// The probes' script item ids, in a block of their own. Each side of each
/// probe takes one, so two sides of one probe never share an item and the
/// store's own item lists stay disjoint.
const CR_ITEM_BASE: u128 = 0x932_0000_0000;

// ── The recording ────────────────────────────────────────────────────────────

/// The `flag` legend rows: the pin's `scriptEvents` values, read off the file
/// and not hard-coded, so a legend that moved fails here and not somewhere
/// downstream as a silently different question.
struct CrLegend {
    collision: u64,
    collision_end: u64,
    collision_start: u64,
    anyobjcollision: u64,
}

/// One `cpart` row. `parent_id` and `link_num` are the pin's own numbers for
/// the part and are compared with the linkset the rig built, which is the only
/// thing that keeps the two from drifting apart.
struct CrPart {
    local_id: u32,
    uuid: Uuid,
    mask: u64,
    parent_id: u32,
    link_num: i32,
}

/// One collider an update named.
struct CrCollider {
    local_id: u32,
    speed: f32,
    position: [f32; 3],
}

/// One raise the sink was handed. `count` is the recording's own column and is
/// compared with the number of keys that follow it, so a row that lost one is
/// caught here and not only by the line comparison downstream.
struct CrRaise {
    seq: u32,
    kind: &'static str,
    dest: u32,
    count: u32,
    keys: Vec<Uuid>,
}

/// One update and everything the pin recorded around it.
struct CrStrike {
    index: u32,
    colliders: Vec<CrCollider>,
    resolving: u32,
    raises: Vec<CrRaise>,
    last_colliders: Vec<u32>,
    last_land: bool,
}

/// One `crase` probe: a struck part, its root when it has one, its partners,
/// and the updates it was driven through.
struct CrProbe {
    name: &'static str,
    mask: u64,
    root_mask: u64,
    pass_collisions: bool,
    volume_detect: bool,
    sound_type: i8,
    struck: CrPart,
    root: Option<CrPart>,
    others: Vec<CrPart>,
    strikes: Vec<CrStrike>,
    /// `(the update it follows, the id that left)`, from the `cremove` rows.
    removals: Vec<(u32, u32)>,
}

/// A probe under construction, so the row walker can close one when the next
/// opens and at the end of the block.
struct CrDraft {
    name: &'static str,
    mask: u64,
    root_mask: u64,
    pass_collisions: bool,
    volume_detect: bool,
    sound_type: i8,
    nstrikes: usize,
    nothers: usize,
    struck: Option<CrPart>,
    root: Option<CrPart>,
    others: Vec<CrPart>,
    strikes: Vec<CrStrike>,
    removals: Vec<(u32, u32)>,
    open: Option<CrStrike>,
}

impl CrDraft {
    fn close(self) -> CrProbe {
        let name = self.name;
        let struck = self
            .struck
            .unwrap_or_else(|| panic!("the {name} probe has no `cpart struck` row"));
        let open = self.open;
        assert!(
            open.is_none(),
            "the {name} probe ends inside an update: a `cstate` row is missing"
        );
        assert_eq!(
            self.strikes.len(),
            self.nstrikes,
            "the {name} probe states {} updates and carries {}",
            self.nstrikes,
            self.strikes.len()
        );
        assert_eq!(
            self.others.len(),
            self.nothers,
            "the {name} probe states {} partners and carries {}",
            self.nothers,
            self.others.len()
        );
        for (position, strike) in self.strikes.iter().enumerate() {
            assert_eq!(
                strike.index as usize, position,
                "the {name} probe's update indices run 0, 1, 2 and not by {} at position {position}",
                strike.index
            );
        }
        for (after, removed) in &self.removals {
            assert!(
                (*after as usize) < self.strikes.len(),
                "the {name} probe removes {removed} after update {after}, which it does not carry"
            );
            assert!(
                self.others.iter().any(|other| other.local_id == *removed),
                "the {name} probe removes {removed}, which no `cpart other` row added"
            );
        }
        CrProbe {
            name: self.name,
            mask: self.mask,
            root_mask: self.root_mask,
            pass_collisions: self.pass_collisions,
            volume_detect: self.volume_detect,
            sound_type: self.sound_type,
            struck,
            root: self.root,
            others: self.others,
            strikes: self.strikes,
            removals: self.removals,
        }
    }
}

/// Column `i` of a row, by name in the panic. Only the inner lifetime is named,
/// because the two borrows are not the same length: the slice's own borrow lasts
/// only as long as the loop reading it and is elided, while the text inside it
/// outlives that borrow because the recording is an `include_str!` and so is
/// `&'static`. That is what lets a probe's name and a raise's event name be
/// stored as `&'static str` in the rows built below rather than copied out of it.
fn cr_col<'b>(tok: &[&'b str], i: usize, line_no: usize, what: &str) -> &'b str {
    tok.get(i).copied().unwrap_or_else(|| {
        panic!(
            "the {what} row at line {line_no} has no column {i}: {:?}",
            tok.join(" ")
        )
    })
}

fn cr_num(tok: &[&str], i: usize, line_no: usize, what: &str) -> u64 {
    let text = cr_col(tok, i, line_no, what);
    text.parse().unwrap_or_else(|error| {
        panic!("the {what} row at line {line_no} has a non-numeric column {i} {text:?}: {error}")
    })
}

fn cr_signed(tok: &[&str], i: usize, line_no: usize, what: &str) -> i32 {
    let text = cr_col(tok, i, line_no, what);
    text.parse().unwrap_or_else(|error| {
        panic!("the {what} row at line {line_no} has a non-integer column {i} {text:?}: {error}")
    })
}

fn cr_flag(tok: &[&str], i: usize, line_no: usize, what: &str) -> bool {
    match cr_col(tok, i, line_no, what) {
        "0" => false,
        "1" => true,
        other => {
            panic!("the {what} row at line {line_no} has the flag {other:?}, which is not 0 or 1")
        }
    }
}

/// One `f32` as the recording writes it: eight uppercase hex digits of its
/// bits, so a position or a speed reads back exactly and not to a precision
/// this file would have to guess.
fn cr_float(tok: &[&str], i: usize, line_no: usize, what: &str) -> f32 {
    let text = cr_col(tok, i, line_no, what);
    let bits = u32::from_str_radix(text, 16).unwrap_or_else(|error| {
        panic!("the {what} row at line {line_no} has a non-hex column {i} {text:?}: {error}")
    });
    f32::from_bits(bits)
}

fn cr_uuid(text: &str, line_no: usize, what: &str) -> Uuid {
    text.parse().unwrap_or_else(|error| {
        panic!("the {what} row at line {line_no} has a uuid that does not parse {text:?}: {error}")
    })
}

fn cr_part_row(tok: &[&str], line_no: usize) -> CrPart {
    CrPart {
        local_id: cr_num(tok, 2, line_no, "cpart") as u32,
        uuid: cr_uuid(cr_col(tok, 3, line_no, "cpart"), line_no, "cpart"),
        mask: cr_num(tok, 4, line_no, "cpart"),
        parent_id: cr_num(tok, 5, line_no, "cpart") as u32,
        link_num: cr_signed(tok, 6, line_no, "cpart"),
    }
}

/// The recording's `case collision-raise` block, parsed whole. Every row the
/// block carries is one of the seven this file knows, and an eighth fails here
/// rather than being skipped: a row this reader does not understand is a
/// witness the replay silently dropped.
fn cr_recording() -> (CrLegend, Vec<CrProbe>) {
    let lines: Vec<&str> = FIXTURE.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| *line == "case collision-raise")
    else {
        panic!("the recording carries no `case collision-raise` case");
    };
    let mut flags: Vec<(&str, u64)> = Vec::new();
    let mut probes: Vec<CrProbe> = Vec::new();
    let mut draft: Option<CrDraft> = None;

    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        let line_no = index + 1;
        // `&'static` because `FIXTURE` is an `include_str!`: a probe's name and
        // an event kind are stored as `&'static str` in the rows built below,
        // and the columns are read straight out of this vector.
        let tok: Vec<&'static str> = line.split_whitespace().collect();
        let Some(first) = tok.first().copied() else {
            continue;
        };
        match first {
            "source" | "sink" => {}
            "case" => break,
            "flag" => flags.push((
                cr_col(&tok, 1, line_no, "flag"),
                cr_num(&tok, 2, line_no, "flag"),
            )),
            "crase" => {
                if let Some(done) = draft.take() {
                    probes.push(done.close());
                }
                draft = Some(CrDraft {
                    name: cr_col(&tok, 1, line_no, "crase"),
                    mask: cr_num(&tok, 2, line_no, "crase"),
                    root_mask: cr_num(&tok, 3, line_no, "crase"),
                    pass_collisions: cr_flag(&tok, 4, line_no, "crase"),
                    volume_detect: cr_flag(&tok, 5, line_no, "crase"),
                    sound_type: cr_signed(&tok, 6, line_no, "crase") as i8,
                    nstrikes: cr_num(&tok, 7, line_no, "crase") as usize,
                    nothers: cr_num(&tok, 8, line_no, "crase") as usize,
                    struck: None,
                    root: None,
                    others: Vec::new(),
                    strikes: Vec::new(),
                    removals: Vec::new(),
                    open: None,
                });
            }
            "cpart" => {
                let probe = draft.as_mut().expect("a cpart row before its crase");
                let row = cr_part_row(&tok, line_no);
                match cr_col(&tok, 1, line_no, "cpart") {
                    "struck" => probe.struck = Some(row),
                    "root" => probe.root = Some(row),
                    "other" => probe.others.push(row),
                    other => panic!(
                        "the cpart row at line {line_no} names the side {other:?}, which is not struck, root or other"
                    ),
                }
            }
            "cstrike" => {
                let probe = draft.as_mut().expect("a cstrike row before its crase");
                assert!(
                    probe.open.is_none(),
                    "the {} probe opens a second update before closing the first at line {line_no}",
                    probe.name
                );
                let count = cr_num(&tok, 2, line_no, "cstrike") as usize;
                assert_eq!(
                    tok.len(),
                    4 + 5 * count,
                    "the cstrike row at line {line_no} states {count} colliders and carries {}",
                    (tok.len() - 4) / 5
                );
                let mut colliders = Vec::with_capacity(count);
                for slot in 0..count {
                    let at = 4 + 5 * slot;
                    colliders.push(CrCollider {
                        local_id: cr_num(&tok, at, line_no, "cstrike") as u32,
                        speed: cr_float(&tok, at + 1, line_no, "cstrike"),
                        position: [
                            cr_float(&tok, at + 2, line_no, "cstrike"),
                            cr_float(&tok, at + 3, line_no, "cstrike"),
                            cr_float(&tok, at + 4, line_no, "cstrike"),
                        ],
                    });
                }
                probe.open = Some(CrStrike {
                    index: cr_num(&tok, 1, line_no, "cstrike") as u32,
                    colliders,
                    resolving: cr_num(&tok, 3, line_no, "cstrike") as u32,
                    raises: Vec::new(),
                    last_colliders: Vec::new(),
                    last_land: false,
                });
            }
            "craise" => {
                let probe = draft.as_mut().expect("a craise row before its cstrike");
                let open = probe
                    .open
                    .as_mut()
                    .expect("a craise row before its cstrike");
                let count = cr_num(&tok, 5, line_no, "craise") as usize;
                assert_eq!(
                    tok.len(),
                    6 + count,
                    "the craise row at line {line_no} states {count} keys and carries {}",
                    tok.len() - 6
                );
                let keys = (0..count)
                    .map(|slot| {
                        cr_uuid(cr_col(&tok, 6 + slot, line_no, "craise"), line_no, "craise")
                    })
                    .collect();
                open.raises.push(CrRaise {
                    seq: cr_num(&tok, 2, line_no, "craise") as u32,
                    kind: match cr_col(&tok, 3, line_no, "craise") {
                        "start" => "start",
                        "collision" => "collision",
                        "end" => "end",
                        other => panic!(
                            "the craise row at line {line_no} names the event {other:?}, which the sink does not raise"
                        ),
                    },
                    dest: cr_num(&tok, 4, line_no, "craise") as u32,
                    count: count as u32,
                    keys,
                });
            }
            "cstate" => {
                let probe = draft.as_mut().expect("a cstate row before its cstrike");
                let mut open = probe.open.take().expect("a cstate row before its cstrike");
                let count = cr_num(&tok, 2, line_no, "cstate") as usize;
                assert_eq!(
                    tok.len(),
                    4 + count,
                    "the cstate row at line {line_no} states {count} ids and carries {}",
                    tok.len() - 4
                );
                assert_eq!(
                    cr_num(&tok, 1, line_no, "cstate") as u32,
                    open.index,
                    "the cstate row at line {line_no} closes update {} and not {}",
                    open.index,
                    cr_num(&tok, 1, line_no, "cstate")
                );
                open.last_colliders = (0..count)
                    .map(|slot| cr_num(&tok, 3 + slot, line_no, "cstate") as u32)
                    .collect();
                open.last_land = cr_flag(&tok, 3 + count, line_no, "cstate");
                probe.strikes.push(open);
            }
            "cremove" => {
                let probe = draft.as_mut().expect("a cremove row before its crase");
                assert_eq!(
                    tok.len(),
                    3,
                    "the cremove row at line {line_no} carries {}, not two columns",
                    tok.len()
                );
                probe.removals.push((
                    cr_num(&tok, 1, line_no, "cremove") as u32,
                    cr_num(&tok, 2, line_no, "cremove") as u32,
                ));
            }
            other => panic!("an unparsed recording line {line_no}: {other:?} in {line:?}"),
        }
    }
    if let Some(done) = draft.take() {
        probes.push(done.close());
    }

    let flag = |name: &str| {
        flags
            .iter()
            .find(|(seen, _)| *seen == name)
            .map(|(_, bits)| *bits)
            .unwrap_or_else(|| panic!("the recording's flag rows carry no {name}"))
    };
    let legend = CrLegend {
        collision: flag("collision"),
        collision_end: flag("collision_end"),
        collision_start: flag("collision_start"),
        anyobjcollision: flag("anyobjcollision"),
    };
    assert_eq!(
        legend.anyobjcollision,
        legend.collision | legend.collision_end | legend.collision_start,
        "anyobjcollision is the union of the three the handlers subscribe, as the recording's own legend states"
    );
    assert!(!probes.is_empty(), "the case block carries no probe");
    (legend, probes)
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// One stored part for the rig: a blank part at the recorded uuid, name and
/// place, with one running LSL item when the side takes a script. The item row
/// is what the start's own re-read requires and what makes the part a script's
/// part, exactly as `collision_detect.rs`'s rig builds it.
fn cr_part(row: &CrPart, item: Option<Uuid>, name: &str) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = row.uuid;
    part.name = name.to_owned();
    part.group_position = CR_PRIM_AT;
    part.offset = [0.0; 3];
    // The recording's own link number, so a linkset probe's child is the child
    // the pin stamped its records with and a solo part is the solo part it
    // stamped them with.
    part.link_num = row.link_num;
    part.velocity = [0.0; 3];
    if let Some(item) = item {
        let mut inventory = crate::xml::blank_item(1);
        inventory.item_id = item;
        inventory.inv_type = INV_TYPE_LSL;
        // The asset-type column, not the inventory-type one: `script_item_ids`
        // reads `AssetType.LSLText`, and a row that carries only the inventory
        // type is invisible to the route's item list.
        inventory.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        inventory.running = true;
        part.items.push(inventory);
    }
    part
}

fn cr_item(probe: usize, side: usize) -> Uuid {
    Uuid::from_u128(CR_ITEM_BASE + (probe as u128) * 8 + side as u128)
}

/// A side's script with its handlers left out: the key helper, then a state
/// entry that says nothing, which is the whole of a side whose mask names none
/// of the three events. The handlers are spliced in before the closing brace.
const CR_SCRIPT_HEAD: &str = r#"string cr_keys(integer n)
{
    string s = (string)n;
    integer i;
    for (i = 0; i < n; i = i + 1)
        s = s + " key " + (string)llDetectedKey(i);
    return s;
}

default
{
    state_entry()
    {
    }
"#;

/// One side's script: the handlers the probe's mask names, each saying the
/// event, the count and every detected key on one channel-0 line.
///
/// The handlers are chosen by **name** and not by bit, because the pin's
/// `scriptEvents` and Ferroan's `ObjectEvent::index` number the same three
/// events differently. A mask with none of the three names produces the state
/// entry alone, which is the pin's `ScriptEvents & ev == 0` at 2942 read the
/// other way round.
fn cr_script(tag: &str, legend: &CrLegend, mask: u64) -> String {
    let mut handlers = String::new();
    for (bit, event, kind) in [
        (legend.collision_start, "collision_start", "start"),
        (legend.collision, "collision", "collision"),
        (legend.collision_end, "collision_end", "end"),
    ] {
        if mask & bit != 0 {
            handlers.push_str(&format!(
                "    {event}(integer n)\n    {{\n        llSay(0, \"{tag} {kind} \" + cr_keys(n));\n    }}\n"
            ));
        }
    }
    let mut source = String::from(CR_SCRIPT_HEAD);
    source.push_str(&handlers);
    source.push_str("}\n");
    source
}

/// Start one side's script on one part, handing its notes to a channel the
/// probe's other sides share.
///
/// One channel and not one per side is what makes the cross-destination order
/// a witness: `linkset-pass` records the child's raise at `seq` 1 and the root's
/// at `seq` 2, and two channels each proving their own single line cannot say
/// which was produced first.
///
/// `what` names the probe and the side, and is in the panic because a start
/// that answers anything other than `Started` is a fault of the rig's own rows
/// and not of the region: `Stopped` says the item named is not stored on the
/// part or its stored running flag is off, and without the name a failure here
/// cannot be told which of the sixteen probes' two sides it was.
fn cr_start(
    frame: &TerrainFrame,
    part: Uuid,
    item: Uuid,
    source: &str,
    tx: &mpsc::Sender<RegionNote>,
    what: &str,
) {
    let script_item = RegionScriptItem {
        item_id: item,
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let sink_tx = tx.clone();
    let sink: RegionSink = Box::new(move |note| {
        let _ = sink_tx.send(note);
    });
    let outcome = frame
        .start_region_script(script_item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    match outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("{what}: the start answered {other:?} and not a started side"),
    }
}

/// Every note the probe's sides produced, in the order the one channel carried
/// them.
#[derive(Default)]
struct CrSink {
    says: Vec<String>,
    settled: usize,
}

fn cr_note(note: RegionNote, got: &mut CrSink, what: &str) {
    match note {
        RegionNote::Says(says) => {
            for say in says {
                assert_eq!(
                    say.channel, 0,
                    "the {what} run said on channel {}",
                    say.channel
                );
                got.says
                    .push(String::from_utf8_lossy(&say.message).into_owned());
            }
        }
        RegionNote::Ran(events) => {
            got.settled += events
                .iter()
                .filter(|(event, completed)| *completed && *event == RanEvent::StateEntry)
                .count();
        }
        RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
        RegionNote::Killed { message } => panic!("the {what} run was killed: {message}"),
    }
}

/// Wait for every side's state entry to have run to completion, which is the
/// witness that the start took and that no side says anything at its start.
fn cr_settle(rx: &mpsc::Receiver<RegionNote>, sides: usize, what: &str) -> CrSink {
    let mut got = CrSink {
        says: Vec::new(),
        settled: 0,
    };
    while got.settled < sides {
        match rx.recv_timeout(CR_WAIT) {
            Ok(note) => cr_note(note, &mut got, what),
            Err(mpsc::RecvTimeoutError::Timeout) => panic!(
                "{what}: {}/{} state entries completed within {CR_WAIT:?}; the lines so far are {:?}",
                got.settled, sides, got.says
            ),
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}'s sink closed"),
        }
    }
    assert!(
        got.says.is_empty(),
        "{what}: a side said {} line(s) at its start: {:?}",
        got.says.len(),
        got.says
    );
    got
}

/// Hand over the `want` lines in order and then hold the channel quiet for
/// [`CR_QUIET`], so a probe that should be silent is proved silent and a probe
/// that should say four is proved to say exactly those four.
fn cr_drain(rx: &mpsc::Receiver<RegionNote>, want: &[String], what: &str, mut got: CrSink) {
    while got.says.len() < want.len() {
        let note = rx.recv_timeout(CR_WAIT).unwrap_or_else(|error| {
            panic!(
                "{what}: only {}/{} of the recorded lines arrived: {error}",
                got.says.len(),
                want.len()
            )
        });
        cr_note(note, &mut got, what);
    }
    loop {
        match rx.recv_timeout(CR_QUIET) {
            Ok(note) => {
                let before = got.says.len();
                cr_note(note, &mut got, what);
                assert_eq!(
                    got.says.len(),
                    before,
                    "{what}: {} more line(s) than the recording allows: {:?}",
                    got.says.len() - before,
                    &got.says[before..]
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}'s sink closed"),
        }
    }
    assert_eq!(
        got.says, want,
        "{what}: the lines the recording says and the lines the scripts said, in order"
    );
}

// ── The case ─────────────────────────────────────────────────────────────────

/// The side a raise's `dest` names, as the tag its script says.
fn cr_tag(probe: &CrProbe, dest: u32) -> String {
    if dest == probe.struck.local_id {
        format!("{} struck", probe.name)
    } else if probe
        .root
        .as_ref()
        .is_some_and(|root| root.local_id == dest)
    {
        format!("{} root", probe.name)
    } else {
        panic!(
            "{}: a raise names the destination {dest}, which is neither the struck part nor its root",
            probe.name
        )
    }
}

/// One `craise` row as the line its script says: the side, the event, the
/// detect count and then one ` key <uuid>` per detected object.
fn cr_line(probe: &CrProbe, raise: &CrRaise) -> String {
    let mut line = format!(
        "{} {} {}",
        cr_tag(probe, raise.dest),
        raise.kind,
        raise.count
    );
    for key in &raise.keys {
        line.push_str(&format!(" key {key}"));
    }
    line
}

/// The recording's local id for a rig one, or the rig one unchanged when the
/// recording names an id the rig never held — which is the point of
/// `unknown-collider` and not a lookup that failed.
fn cr_named(map: &[(u32, u32)], from: u32) -> u32 {
    map.iter()
        .find(|(key, _)| *key == from)
        .map(|(_, value)| *value)
        .unwrap_or(from)
}

fn cr_probe(index: usize, probe: &CrProbe, legend: &CrLegend) {
    let name = probe.name;

    // ---- the groups, struck's first and root-first inside it ----
    let struck_item = cr_item(index, 0);
    let root_item = cr_item(index, 1);
    let mut parts = Vec::new();
    if let Some(root) = &probe.root {
        // The root takes a script of its own: 2954 tests the *root part's*
        // `ScriptEvents`, so a linkset probe's root is a scripted part and not
        // an inert anchor. Its item is the second of the probe's two, and a
        // start on an item the store does not hold answers `Stopped`.
        parts.push(cr_part(root, Some(root_item), "Root"));
    }
    let mut struck = cr_part(&probe.struck, Some(struck_item), "Struck");
    // 3108's gate, `m_flags & PrimFlags.JointLP2P`, and 2948's
    // `PassCollisions`. Both are stored fields the pin's case set on the part
    // and not calls its script made, so the rig sets them the same way.
    if probe.volume_detect {
        struck.flags |= crate::stored_scene::VOLUME_DETECT;
    }
    if probe.pass_collisions {
        struck.pass_collisions = true;
    }
    struck.collision_sound_type = probe.sound_type;
    parts.push(struck);
    let mut groups = vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }];
    for other in &probe.others {
        // A partner with a mask of its own would be a scripted collider this
        // file does not rig, and the recording has none.
        assert_eq!(
            other.mask, 0,
            "{name}: the partner {} carries the mask {}, so the probe rigs a scripted collider this file does not build",
            other.local_id, other.mask
        );
        groups.push(ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cr_part(other, None, "Other")],
        });
    }

    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None)
        .unwrap_or_else(|error| panic!("{name}: the frame opened: {error}"));
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle answered")
        .expect("the frame's worker started no script thread");
    thread
        .set_region_clock(Some(CR_BASE_MS))
        .expect("the clock froze");

    // ---- the recording's local ids against the ids the store admitted ----
    //
    // The probe admits struck's group first and root-first inside it, so the
    // recording's numbering (struck 1, partners 2 to 4, a root 9) and the rig's
    // are not the same. Every id is read back off the store and not assumed,
    // and the order is asserted, because a map built on an assumption would
    // answer the wrong question and still answer one.
    let admitted = |uuid: Uuid| -> u32 {
        frame
            .objects
            .local_id_of_uuid(uuid)
            .unwrap_or_else(|| panic!("{name}: no admitted part carries {uuid}"))
    };
    let struck_rig = admitted(probe.struck.uuid);
    let mut to_rig = vec![(probe.struck.local_id, struck_rig)];
    if let Some(root) = &probe.root {
        let root_rig = admitted(root.uuid);
        assert!(
            root_rig < struck_rig,
            "{name}: the linkset admits root-first, as the store admits them: root {root_rig}, struck {struck_rig}"
        );
        assert_eq!(
            probe.struck.parent_id, root.local_id,
            "{name}: the struck part's recorded parent is {} and its root is {}",
            probe.struck.parent_id, root.local_id
        );
        assert_eq!(
            root.parent_id, 0,
            "{name}: the recording's root carries the parent id {} and is not a root",
            root.parent_id
        );
        to_rig.push((root.local_id, root_rig));
    } else {
        assert_eq!(
            probe.struck.parent_id, 0,
            "{name}: the struck part carries the parent id {} in a probe with no root",
            probe.struck.parent_id
        );
    }
    for other in &probe.others {
        let other_rig = admitted(other.uuid);
        assert!(
            other_rig > struck_rig,
            "{name}: a partner admits after the struck group, as the store admits them: {} and {other_rig}",
            struck_rig
        );
        to_rig.push((other.local_id, other_rig));
    }

    // ---- the scripts ----
    let (tx, rx) = mpsc::channel();
    let sides = if probe.root.is_some() { 2 } else { 1 };
    let struck_tag = format!("{name} struck");
    cr_start(
        &frame,
        probe.struck.uuid,
        struck_item,
        &cr_script(&struck_tag, legend, probe.mask),
        &tx,
        &struck_tag,
    );
    if let Some(root) = &probe.root {
        let root_tag = format!("{name} root");
        cr_start(
            &frame,
            root.uuid,
            root_item,
            &cr_script(&root_tag, legend, probe.root_mask),
            &tx,
            &root_tag,
        );
    }
    let got = cr_settle(&rx, sides, name);

    // ---- the updates ----
    let mut want: Vec<String> = Vec::new();
    let mut last_seq = 0u32;
    for strike in &probe.strikes {
        // The part this probe took out of the graph after the previous update,
        // if it took one out. A `cremove` row's index is the update it follows,
        // so it is applied before the update after that one and the update sees
        // the store as the pin's did when it ran.
        for (after, removed) in &probe.removals {
            if after.saturating_add(1) != strike.index {
                continue;
            }
            let partner = cr_named(&to_rig, *removed);
            assert!(
                frame.objects.remove_group(partner),
                "{name}: the group holding the recorded partner {removed} leaves the store"
            );
            assert!(
                frame.objects.parts_of(partner).is_none(),
                "{name}: the recorded partner {removed} is still in the store after its removal, so the zero detect count the second update records is not the one being replayed"
            );
        }

        // 2913's and 2921's lookup, re-answered by the store. This is the
        // `resolving` column's witness: the recording states which of the
        // update's ids the pin could turn into a detected object, and the store
        // has to agree before any silence downstream can be read as the detect
        // count. The replay answers the part half of that lookup and not the
        // presence half, which is the same answer here because no probe in this
        // case holds a presence; were one to, the comparison below would fire
        // rather than pass quietly.
        let resolving = strike
            .colliders
            .iter()
            .filter(|collider| {
                // 2910-2911: terrain is not a detected object, and the pin's
                // own count skips it for the same reason.
                collider.local_id != 0
                    && frame
                        .objects
                        .parts_of(cr_named(&to_rig, collider.local_id))
                        .is_some()
            })
            .count();
        assert_eq!(
            resolving as u32, strike.resolving,
            "{name} update {}: the pin resolved {} of the update's ids and the store resolves {}",
            strike.index, strike.resolving, resolving
        );

        let colliders = strike
            .colliders
            .iter()
            .map(|collider| {
                (
                    cr_named(&to_rig, collider.local_id),
                    ferroan_physics::KeptContact {
                        position: collider.position,
                        normal: [0.0, 0.0, 1.0],
                        relative_speed: collider.speed,
                        feet: true,
                    },
                )
            })
            .collect();
        frame
            .collision_sound(ferroan_physics::Delivery {
                prim: struck_rig,
                colliders,
                avatar: false,
            })
            .unwrap_or_else(|error| panic!("{name}: update {} was refused: {error}", strike.index));
        wait_frames(&frame, 2);

        // The state the next update reads, off the store and not off a script.
        // The recording's column is read *into* the rig's numbering rather than
        // the store's read out of it, so the two lists are compared in one
        // numbering and the comparison is against the store and not against a
        // map. `cr_named`'s fallback is right here for the same reason it is
        // right at the delivery: `unknown-collider` names an id the rig never
        // admitted, the store holds it unchanged, and so does the pin.
        let state = frame.objects.part_sound_state(struck_rig);
        let committed: Vec<u32> = strike
            .last_colliders
            .iter()
            .map(|id| cr_named(&to_rig, *id))
            .collect();
        assert_eq!(
            state.last_colliders, committed,
            "{name} update {}: the list the next update reads",
            strike.index
        );
        assert_eq!(
            state.last_land_collide, strike.last_land,
            "{name} update {}: the land flag the next update reads",
            strike.index
        );

        for raise in &strike.raises {
            assert!(
                raise.seq > last_seq,
                "{name}: the sink's seq column ran backwards, {} after {last_seq}",
                raise.seq
            );
            last_seq = raise.seq;
            want.push(cr_line(probe, raise));
        }
    }

    cr_drain(&rx, &want, name, got);
}

// ── The case list ────────────────────────────────────────────────────────────

/// Every probe the recording carries, replayed from the contact to the line the
/// script says. One test and not sixteen, because the recording is one block
/// and a probe the parser does not understand has to fail the block and not be
/// skipped by a filter that names the ones it does.
#[test]
fn the_recorded_collision_raises_replay_from_the_contact_to_the_line() {
    let (legend, probes) = cr_recording();
    assert_eq!(
        probes.len(),
        16,
        "the recording carries {} collision-raise probes; a probe added or dropped changes what this file replays and the count here is the witness that all of them ran",
        probes.len()
    );
    for (index, probe) in probes.iter().enumerate() {
        cr_probe(index, probe, &legend);
    }
}
