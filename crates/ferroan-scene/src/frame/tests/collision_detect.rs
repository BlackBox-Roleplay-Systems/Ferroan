// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q928 (P4.20d3d), the scene half: the detect array and the route driven
//! through the production door [`TerrainFrame::collision_events`] and read back
//! by a real script on the frame's own script thread.
//!
//! Every case builds one linkset — a root at link number 1 and a child at link
//! number 2 — and two collider parts in groups of their own, then drives the
//! door with the child as the struck part and both colliders as the set it
//! struck. Each side's script says the five getters the row's evidence names,
//! once per record: `llDetectedKey`, `llDetectedType`,
//! `llDetectedLinkNumber`, `llDetectedPos` and `llDetectedVel`. The key and
//! the type are said as the engine converts them, which
//! `fixtures/script-oracle/detect.txt`'s own `touch key …` line and
//! `sensors.lsl`'s type read pin; the two vectors are said with the same
//! five-decimal conversion `detected-pose.txt`'s `pos <30.25000, 61.50000,
//! 44.75000>` line pins, so a position that read the struck part's instead of
//! the collider's, or a velocity that read zero where physics left a value,
//! fails by name and not by a count.
//!
//! Three of the five cases below are cases `fixtures/script-oracle/status.txt`'s
//! `passcollide` section witnessed at the pin, and two have no case there, as
//! their own bullets name. Every `pc-` case named below is one of that
//! section's eight, and the file is the Q469 Status oracle's recording and not a
//! new one. All five are driven here through the door that builds the array
//! rather than the test-only one that is handed it
//! (`TerrainFrame::script_collision`):
//!
//! - a struck part whose scripts take the collision and whose filter drops one
//!   collider keeps the event and its root hears nothing, because the part
//!   carries no `llPassCollisions` (`SceneObjectPart.cs` 2942-2949, the
//!   recording's `pc-drop`);
//! - a struck part whose scripts take no hand for it posts nothing of its own
//!   and its root takes the event on the root's own mask alone (2954, which
//!   the recording's `passcollide` section carries no case for — the C# lines
//!   and the route's own tests at `ferroan-scripting`'s `touchcollision` are
//!   the witness);
//! - a struck part that holds no script **row** at all — no LSL inventory row,
//!   and not merely a script that takes no hand — passes the collision up the
//!   same way, the root's notification then turning on the caller's own gate at
//!   2989, `ScriptEvents | ParentGroup.RootPart.ScriptEvents`, which the
//!   recording carries no case for either;
//! - the two notifications carry the arrays built for each part, so a root
//!   whose own filter drops a collider says one record where the struck part
//!   says two (2943, 2956 and `PhloxEngine.cs` 1257-1276, the recording's
//!   `pc-root-filter`);
//! - a struck part whose filter drops every collider notifies nothing at all,
//!   empty array and all (2945), and its `PassCollisions` is read anyway
//!   before the walk returns (2948), so the root hears nothing either (the
//!   recording's `pc-all-drop`).
//!
//! The link number is the one field the two arrays share and the one that
//! tells them apart: `CreateDetObject` stamps `linkNumber = LinkNum` (2860),
//! `LinkNum` being the *struck* part's on both of `CreateColliderArgs`'s two
//! calls, so the root's event carries 2 and not the root's own 1. The
//! recording's `pc-pass` case witnesses it on the root's records too
//! (`record pc-pass-root 0 … link 2`), and the second case below reads it back
//! through the real getter.
//!
//! What these cases do not carry is the raise. `PhysicsCollision` (2982-3129)
//! keeps the started, ended and continuing collider lists between frames and
//! calls `SendCollisionEvent` once per list; that state and those three calls
//! are Q932, the item that raises the events from contacts, and it reaches the
//! array built here through this door. The land half — `SendLandCollisionEvent`
//! (2963-2980) and `CreateDetObjectForGround` (2887-2901) — goes with it.

use super::*;
use ferroan_scripting::{
    DETECT_TYPE_ACTIVE, DETECT_TYPE_AGENT, DETECT_TYPE_PASSIVE, DETECT_TYPE_SCRIPTED, DetectVars,
    ObjectEvent, RanEvent, RegionNote,
};
use std::sync::mpsc;
use std::time::Duration;
use uuid::Uuid;

/// The longest the test waits for a sink note or a frame answer, as the two
/// collision replays beside this one wait.
const CD_WAIT: Duration = Duration::from_secs(60);

/// The quiet window after the expected lines: a side that should be silent is
/// proved silent and not merely unchecked.
const CD_QUIET: Duration = Duration::from_secs(2);

/// The frozen clock's base, as the frame's other script replays freeze it.
const CD_BASE_MS: u64 = 5_000;

/// The linkset's two parts and the two colliders, in this row's own uuid block.
const CD_ROOT_UUID: u128 = 0x928_0001;
const CD_CHILD_UUID: u128 = 0x928_0002;
const CD_BOX_UUID: u128 = 0x928_0091;
const CD_CRATE_UUID: u128 = 0x928_0092;

/// The two scripts' item ids. The parts admit in the group order and the items
/// ride their own part, so each side's script is started on the part it reads.
const CD_ROOT_ITEM: u128 = 0x928_0101;
const CD_CHILD_ITEM: u128 = 0x928_0102;

/// Where the linkset stands, where the child sits in it, and where the two
/// colliders are. The child's offset is the recording's own child offset.
const CD_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];
const CD_CHILD_OFFSET: [f32; 3] = [0.0, 0.5, 0.0];
const CD_BOX_AT: [f32; 3] = [30.25, 61.5, 44.75];
const CD_CRATE_AT: [f32; 3] = [-8.0, 12.5, 4.25];

/// The box's velocity, which `Populate`'s part branch types the record from
/// (`Helpers.cs` 295-298): a moving collider reads [`DETECT_TYPE_ACTIVE`] and
/// a still one [`DETECT_TYPE_PASSIVE`]. The crate carries none, so the pair
/// witnesses both branches of that test and not only one.
const CD_BOX_VEL: [f32; 3] = [1.5, -2.5, 3.5];
const CD_CRATE_VEL: [f32; 3] = [0.0; 3];

// ── The rig ──────────────────────────────────────────────────────────────────

/// One stored part for the rig: a blank part at the given uuid, name and place,
/// carrying a velocity and one running LSL item when it names them. The item
/// row is what the start's own re-read requires and what makes the part a
/// script's part.
fn cd_part(
    uuid: Uuid,
    name: &str,
    at: [f32; 3],
    offset: [f32; 3],
    link_num: i32,
    velocity: [f32; 3],
    item: Option<Uuid>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.name = name.to_owned();
    part.group_position = at;
    part.offset = offset;
    part.link_num = link_num;
    part.velocity = velocity;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = item;
        row.inv_type = INV_TYPE_LSL;
        // The asset-type column, not the inventory-type one: `script_item_ids`
        // reads `AssetType.LSLText` (`PhloxEngine.cs` 2036-2044's own filter),
        // and a row that carries only the inventory type is invisible to the
        // route's item list, so the thread would hold no session to post to.
        row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The region ini the rig opens on: the startup keys the two collision replays
/// beside this one carry, and no zone key — this row reads no clock.
fn cd_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// A frame holding the linkset and the two colliders, each collider in a group
/// of its own so it is its own root and its own group's scripts decide its
/// type. The linkset admits first and its two parts root-first, as the store
/// admits them.
fn cd_frame() -> TerrainFrame {
    cd_frame_with_child_item(Some(Uuid::from_u128(CD_CHILD_ITEM)))
}

/// [`cd_frame`], with the struck child's own LSL row optional.
///
/// `None` builds a part the store holds with **no** script row at all, which is
/// not the same as a part whose script takes no hand: the former answers
/// `StoredScene::script_item_ids` with `Some` empty and the latter with a list
/// of ids no started session subscribes (`stored_scene.rs`'s own doc on that
/// read, "some empty when the part holds no script row"). The route's item list
/// comes from the stored rows and not from what was started, so the two are
/// distinct inputs to the thread's gate and each needs its own case.
fn cd_frame_with_child_item(child_item: Option<Uuid>) -> TerrainFrame {
    let groups = Arc::new(vec![
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![
                cd_part(
                    Uuid::from_u128(CD_ROOT_UUID),
                    "Prim",
                    CD_PRIM_AT,
                    [0.0; 3],
                    1,
                    [0.0; 3],
                    Some(Uuid::from_u128(CD_ROOT_ITEM)),
                ),
                cd_part(
                    Uuid::from_u128(CD_CHILD_UUID),
                    "Child",
                    CD_PRIM_AT,
                    CD_CHILD_OFFSET,
                    2,
                    [0.0; 3],
                    child_item,
                ),
            ],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cd_part(
                Uuid::from_u128(CD_BOX_UUID),
                "box",
                CD_BOX_AT,
                [0.0; 3],
                1,
                CD_BOX_VEL,
                None,
            )],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cd_part(
                Uuid::from_u128(CD_CRATE_UUID),
                "crate",
                CD_CRATE_AT,
                [0.0; 3],
                1,
                CD_CRATE_VEL,
                None,
            )],
        },
    ]);
    TerrainFrame::with_object_settings(
        None,
        None,
        groups,
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        cd_config(),
    )
    .expect("the frame opened")
}

/// The frame's script thread, frozen at the base before any drive.
fn cd_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle answered")
        .expect("the frame's worker started no script thread");
    thread
        .set_region_clock(Some(CD_BASE_MS))
        .expect("the clock froze");
    thread
}

/// The local ids the rig's three groups admit, asserted and not assumed: the
/// linkset admits first and root-first, so the struck child is 2 and the two
/// colliders are 3 and 4.
fn cd_ids(frame: &TerrainFrame) -> (u32, u32, u32, u32) {
    let local = |uuid: Uuid| {
        frame
            .objects
            .local_id_of_uuid(uuid)
            .unwrap_or_else(|| panic!("no live part carries {uuid}"))
    };
    (
        local(Uuid::from_u128(CD_ROOT_UUID)),
        local(Uuid::from_u128(CD_CHILD_UUID)),
        local(Uuid::from_u128(CD_BOX_UUID)),
        local(Uuid::from_u128(CD_CRATE_UUID)),
    )
}

// ── The scripts ──────────────────────────────────────────────────────────────

/// One side's script: a state entry that makes the two calls a case needs and
/// a `collision_start` handler that says the five getters the row's evidence
/// names, once per record.
///
/// `filter` is the argument list of an `llCollisionFilter` call and `pass` adds
/// `llPassCollisions(TRUE)`; both are the calls the recording's own cases make,
/// and a scene call is applied before it answers (`executor.cpp` 3166, 3189),
/// so a state entry that completed has stored them and a drive issued after
/// [`cd_settle`] consults the part the pin's harness would have consulted.
fn cd_script(tag: &str, filter: &str, pass: bool) -> String {
    let mut entry = String::new();
    if !filter.is_empty() {
        entry.push_str(&format!("        llCollisionFilter({filter});\n"));
    }
    if pass {
        entry.push_str("        llPassCollisions(TRUE);\n");
    }
    format!(
        r#"default
{{
    state_entry()
    {{
{entry}    }}
    collision_start(integer n)
    {{
        llSay(0, "{tag} detect " + (string)n);
        integer i;
        for (i = 0; i < n; i = i + 1)
        {{
            vector p = llDetectedPos(i);
            vector v = llDetectedVel(i);
            llSay(0, "{tag} rec " + (string)i
                + " key " + (string)llDetectedKey(i)
                + " type " + (string)llDetectedType(i)
                + " link " + (string)llDetectedLinkNumber(i)
                + " pos " + (string)p
                + " vel " + (string)v);
        }}
    }}
}}
"#
    )
}

/// A side whose scripts take no hand for the collision: the state entry alone,
/// which is the pin's `ScriptEvents & ev == 0` at 2942.
fn cd_idle_script() -> String {
    "default\n{\n    state_entry()\n    {\n    }\n}\n".to_owned()
}

/// The region start of one side's script through the frame, the production
/// path's: the frame's own handler, the script thread's region-start command,
/// and the scene calls answered on the frame thread in frame order (D39). The
/// start's own two flags are not asserted, as `status_replay.rs`'s
/// `start_st_script` names why, and the sink's channel comes back for the
/// settle and the drain.
fn cd_start(
    frame: &TerrainFrame,
    part: Uuid,
    item: Uuid,
    source: &str,
) -> mpsc::Receiver<RegionNote> {
    let script_item = RegionScriptItem {
        item_id: item,
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(script_item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    match outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("the side did not start: {other:?}"),
    }
    rx
}

// ── The sink ─────────────────────────────────────────────────────────────────

/// One side's collected notes: the say lines in order and whether its state
/// entry completed.
#[derive(Default)]
struct CdDrain {
    says: Vec<String>,
    settled: bool,
}

fn cd_note(note: RegionNote, what: &str, got: &mut CdDrain) {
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
            got.settled |= events
                .iter()
                .any(|(event, completed)| *completed && *event == RanEvent::StateEntry);
        }
        RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
        RegionNote::Killed { message } => panic!("the {what} run was killed: {message}"),
    }
}

/// One side's settle: the wait for its state entry to have run to completion,
/// which is the witness that the filter and pass calls it made are stored.
fn cd_settle(rx: &mpsc::Receiver<RegionNote>, what: &str) -> CdDrain {
    let mut got = CdDrain::default();
    while !got.settled {
        match rx.recv_timeout(CD_WAIT) {
            Ok(note) => cd_note(note, what, &mut got),
            Err(mpsc::RecvTimeoutError::Timeout) => panic!(
                "{what}'s state entry did not complete within {CD_WAIT:?}; its lines so far are {:?}",
                got.says
            ),
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}'s sink closed"),
        }
    }
    got
}

/// One side's drain: the `want` lines it hands over and then a quiet window
/// that proves nothing further arrived. The settle's own lines ride in, so the
/// start's silence costs nothing and is proved once.
fn cd_drain(rx: &mpsc::Receiver<RegionNote>, want: usize, what: &str, mut got: CdDrain) -> CdDrain {
    while got.says.len() < want {
        let note = rx.recv_timeout(CD_WAIT).unwrap_or_else(|error| {
            panic!(
                "only {:?} of the {what} {want} lines arrived: {error}",
                got.says
            )
        });
        cd_note(note, what, &mut got);
    }
    loop {
        match rx.recv_timeout(CD_QUIET) {
            Ok(note) => {
                let before = got.says.len();
                cd_note(note, what, &mut got);
                assert_eq!(
                    got.says.len(),
                    before,
                    "the {what} side said {} more lines than the case allows: {:?}",
                    got.says.len() - before,
                    &got.says[before..]
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}'s sink closed"),
        }
    }
    got
}

// ── The expected lines ───────────────────────────────────────────────────────

/// A vector as the engine's `(string)` conversion writes it: five decimals and
/// a space after each comma, the form `detected-pose.txt`'s `pos` line holds.
fn cd_vec(v: [f32; 3]) -> String {
    format!("<{:.5}, {:.5}, {:.5}>", v[0], v[1], v[2])
}

/// One record's five lines, as the script says them. `link` is the **struck**
/// part's link number on both sides of the route, which is the pin's quirk at
/// 2860 and the one field the two arrays share.
fn cd_record(
    tag: &str,
    index: usize,
    key: Uuid,
    kind: i32,
    link: i32,
    pos: [f32; 3],
    vel: [f32; 3],
) -> String {
    format!(
        "{tag} rec {index} key {key} type {kind} link {link} pos {} vel {}",
        cd_vec(pos),
        cd_vec(vel)
    )
}

/// The two colliders' expected records, in the caller's order: the box moving
/// and therefore [`DETECT_TYPE_ACTIVE`], the crate still and therefore
/// [`DETECT_TYPE_PASSIVE`], neither with a script in its own group so neither
/// takes the `DETECT_TYPE_SCRIPTED` bit, and both stamped with the struck
/// child's link number 2.
fn cd_box(tag: &str, index: usize) -> String {
    cd_record(
        tag,
        index,
        Uuid::from_u128(CD_BOX_UUID),
        DETECT_TYPE_ACTIVE,
        2,
        CD_BOX_AT,
        CD_BOX_VEL,
    )
}

fn cd_crate(tag: &str, index: usize) -> String {
    cd_record(
        tag,
        index,
        Uuid::from_u128(CD_CRATE_UUID),
        DETECT_TYPE_PASSIVE,
        2,
        CD_CRATE_AT,
        CD_CRATE_VEL,
    )
}

/// One side's count line, as the script says it before its records.
fn cd_count(tag: &str, n: usize) -> String {
    format!("{tag} detect {n}")
}

// ── The cases ────────────────────────────────────────────────────────────────

/// A struck part whose scripts take the collision keeps it, and its root hears
/// nothing: the part's filter drops the box by name (the recording's `pc-drop`
/// stores `filter child type=1 name=626f78`), the child's array carries the
/// crate alone, and with no `llPassCollisions` the pin returns at 2949 before
/// the root branch.
#[test]
fn a_struck_part_that_takes_the_collision_keeps_it_and_its_root_hears_nothing() {
    let frame = cd_frame();
    cd_thread(&frame);
    let (root_id, child_id, box_id, crate_id) = cd_ids(&frame);
    assert!(
        root_id < child_id && child_id < box_id && box_id < crate_id,
        "the three groups admit in order and the linkset root-first, as the store admits them: {root_id} {child_id} {box_id} {crate_id}"
    );

    let root_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_ROOT_UUID),
        Uuid::from_u128(CD_ROOT_ITEM),
        &cd_script("root", "", false),
    );
    let child_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_CHILD_UUID),
        Uuid::from_u128(CD_CHILD_ITEM),
        &cd_script("child", "\"box\", \"\", FALSE", false),
    );
    let root_notes = cd_settle(&root_rx, "the root side");
    let child_notes = cd_settle(&child_rx, "the child side");
    assert!(
        root_notes.says.is_empty(),
        "the root side says nothing at its start"
    );
    assert!(
        child_notes.says.is_empty(),
        "the child side says nothing at its start"
    );

    frame
        .collision_events(
            ObjectEvent::CollisionStart,
            child_id,
            vec![box_id, crate_id],
        )
        .expect("the door was accepted");

    let child = cd_drain(&child_rx, 2, "the child side", child_notes);
    assert_eq!(
        child.says,
        vec![cd_count("child", 1), cd_crate("child", 0),],
        "the child's array carries the crate alone, stamped with the child's own link number"
    );
    let root = cd_drain(&root_rx, 0, "the root side", root_notes);
    assert!(
        root.says.is_empty(),
        "the root heard nothing: the struck part took the collision and carries no llPassCollisions"
    );
}

/// A struck part whose scripts take no hand for the collision posts nothing of
/// its own, and its root takes the event on the root's mask alone (2954). The
/// root's records carry the **struck** part's link number, 2 and not the root's
/// own 1, which is the pin's `linkNumber = LinkNum` at 2860 read off the part
/// the update named; the recording's `pc-pass` case witnesses the same on the
/// root's records (`record pc-pass-root 0 … link 2`).
#[test]
fn the_root_takes_a_collision_the_struck_part_has_no_handler_for() {
    let frame = cd_frame();
    cd_thread(&frame);
    let (_root_id, child_id, box_id, crate_id) = cd_ids(&frame);

    let root_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_ROOT_UUID),
        Uuid::from_u128(CD_ROOT_ITEM),
        &cd_script("root", "", false),
    );
    let child_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_CHILD_UUID),
        Uuid::from_u128(CD_CHILD_ITEM),
        &cd_idle_script(),
    );
    let root_notes = cd_settle(&root_rx, "the root side");
    let child_notes = cd_settle(&child_rx, "the child side");

    frame
        .collision_events(
            ObjectEvent::CollisionStart,
            child_id,
            vec![box_id, crate_id],
        )
        .expect("the door was accepted");

    let root = cd_drain(&root_rx, 3, "the root side", root_notes);
    assert_eq!(
        root.says,
        vec![cd_count("root", 2), cd_box("root", 0), cd_crate("root", 1),],
        "the root took the event, with the struck part's link number on both records and the box's own velocity typing it active"
    );
    let child = cd_drain(&child_rx, 0, "the child side", child_notes);
    assert!(
        child.says.is_empty(),
        "the struck part's scripts subscribe no collision event, so the pin's gate posts nothing to it"
    );
}

/// A struck part that holds **no script row at all** - not one whose script
/// takes no hand, as the case above is, but one with no LSL inventory row -
/// still passes the collision up to a scripted root, and the root's records
/// carry the same link number.
///
/// The pin reaches the root by two reads that agree. 2942's
/// `(ScriptEvents & ev) != 0` is clear for a part with no scripts, so the
/// destination's branch - `PassCollisions` at 2948 and its `return` at 2949
/// included - is skipped and 2952's root test runs; and the caller's gate at
/// 2989, `ScriptEvents | ParentGroup.RootPart.ScriptEvents`, is the same
/// fall-through read once before the method is entered at all. A route whose
/// item list is empty answers the thread's gate the same way: with no items the
/// destination is not handled and `to_root` is true whatever `pass_collisions`
/// says.
///
/// What the case does **not** witness is a divergence this row carried and the
/// review of it caught: the frame once stood the whole post down when the
/// struck part had no script rows to carry, which reads as a plausible reading
/// of 2942 and would have dropped the root's notification.
/// `StoredScene::script_item_ids` answers `Some` empty for such a part and
/// `None` only for a hidden or unknown one - the two conditions
/// `StoredScene::parts_of` has already rejected by the time this method reads
/// it - so the guard could not fire and the root was never in fact dropped.
/// The guard is gone and this case holds the behaviour it appeared to threaten.
#[test]
fn a_struck_part_with_no_script_row_still_passes_up_to_a_scripted_root() {
    let frame = cd_frame_with_child_item(None);
    cd_thread(&frame);
    let (_root_id, child_id, box_id, crate_id) = cd_ids(&frame);

    let root_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_ROOT_UUID),
        Uuid::from_u128(CD_ROOT_ITEM),
        &cd_script("root", "", false),
    );
    let root_notes = cd_settle(&root_rx, "the root side");

    frame
        .collision_events(
            ObjectEvent::CollisionStart,
            child_id,
            vec![box_id, crate_id],
        )
        .expect("the door was accepted");

    let root = cd_drain(&root_rx, 3, "the root side", root_notes);
    assert_eq!(
        root.says,
        vec![cd_count("root", 2), cd_box("root", 0), cd_crate("root", 1),],
        "the root took the collision of a child that holds no script, with the child's link number on both records"
    );
}

/// The two notifications carry the arrays built for each part: the root's own
/// filter drops the box, so the root says one record where the struck part says
/// two (`PhloxEngine.cs` 1257-1276's second consult, the recording's
/// `pc-root-filter` storing `filter root type=1 name=626f78` and
/// `pass child 1`).
#[test]
fn each_part_reads_the_array_its_own_filter_left() {
    let frame = cd_frame();
    cd_thread(&frame);
    let (_root_id, child_id, box_id, crate_id) = cd_ids(&frame);

    let root_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_ROOT_UUID),
        Uuid::from_u128(CD_ROOT_ITEM),
        &cd_script("root", "\"box\", \"\", FALSE", false),
    );
    let child_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_CHILD_UUID),
        Uuid::from_u128(CD_CHILD_ITEM),
        &cd_script("child", "", true),
    );
    let root_notes = cd_settle(&root_rx, "the root side");
    let child_notes = cd_settle(&child_rx, "the child side");

    frame
        .collision_events(
            ObjectEvent::CollisionStart,
            child_id,
            vec![box_id, crate_id],
        )
        .expect("the door was accepted");

    let child = cd_drain(&child_rx, 3, "the child side", child_notes);
    assert_eq!(
        child.says,
        vec![
            cd_count("child", 2),
            cd_box("child", 0),
            cd_crate("child", 1),
        ],
        "the struck part's own filter takes both colliders"
    );
    let root = cd_drain(&root_rx, 2, "the root side", root_notes);
    assert_eq!(
        root.says,
        vec![cd_count("root", 1), cd_crate("root", 0),],
        "the root's filter drops the box, so its array — and the count its script reads — is the root's own"
    );
}

/// A struck part whose filter drops every collider notifies nothing, and its
/// `PassCollisions` is read anyway before the walk returns, so the root hears
/// nothing either (2945 and 2948, the recording's `pc-all-drop` storing
/// `filter child type=-1 name=` and `pass child 0`).
#[test]
fn a_struck_part_that_filters_every_colliders_notifies_no_root() {
    let frame = cd_frame();
    cd_thread(&frame);
    let (_root_id, child_id, box_id, crate_id) = cd_ids(&frame);

    let root_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_ROOT_UUID),
        Uuid::from_u128(CD_ROOT_ITEM),
        &cd_script("root", "", true),
    );
    let child_rx = cd_start(
        &frame,
        Uuid::from_u128(CD_CHILD_UUID),
        Uuid::from_u128(CD_CHILD_ITEM),
        &cd_script("child", "\"\", \"\", FALSE", false),
    );
    let root_notes = cd_settle(&root_rx, "the root side");
    let child_notes = cd_settle(&child_rx, "the child side");

    frame
        .collision_events(
            ObjectEvent::CollisionStart,
            child_id,
            vec![box_id, crate_id],
        )
        .expect("the door was accepted");

    let child = cd_drain(&child_rx, 0, "the child side", child_notes);
    assert!(
        child.says.is_empty(),
        "the struck part's filter dropped every collider, so its array came back empty and 2945 notifies nothing"
    );
    let root = cd_drain(&root_rx, 0, "the root side", root_notes);
    assert!(
        root.says.is_empty(),
        "and the pass flag was read anyway: the struck part takes the collision and carries no llPassCollisions, so 2949 returns before the root branch"
    );
}
// ── The presence branch, which no part reaches ────────────────────────────────

/// The avatar's uuid, the local id its character seat carries and where it
/// stands. A character seat's local id is the collider's local id: a physics
/// delivery names an avatar by it and `CreateColliderArgs`'s presence branch
/// (2918-2927) resolves it back through the seat.
const CD_AVATAR_UUID: u128 = 0x928_0021;
const CD_AVATAR_SEAT: u32 = 700;
const CD_AVATAR_AT: [f32; 3] = [128.0, 128.0, 30.0];
const CD_AVATAR_VEL: [f32; 3] = [1.0, -2.0, 0.5];

/// The link number `CreateColliderArgs` stamps every record with. It is the
/// struck part's, and this rig's struck part is a stand-in at link 2.
const CD_STAMP: i32 = 2;

/// A local id no part and no seat carries. The pin's `GetScenePresence`
/// answers null for it (2920) and the walk passes over, so the array holds
/// one record and not three.
const CD_STRANGER_ID: u32 = 4242;

/// One part as the destination the array is built for, in a scene built by
/// hand. The four cases above drive the frame's own door; a presence has no
/// door there, because `TerrainFrame` admits none, so this branch is reached
/// on a bare [`Scene`] the way `avatar_collision.rs` reaches its own.
///
/// `velocity` is 2874's `velVector` and 2881's test reads it, `npc` is 2875's
/// ternary, and `seated` is 2879's `IsSatOnObject`. The three are independent
/// so a case can hold one of 2879-2883's arms open and the others shut.
fn cd_avatar_scene(velocity: [f32; 3], npc: bool, seated: bool) -> (Scene, u32, Uuid) {
    let agent = Uuid::from_u128(CD_AVATAR_UUID);
    let dest_uuid = Uuid::from_u128(CD_ROOT_UUID);
    let groups = vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![cd_part(
            dest_uuid, "Prim", CD_PRIM_AT, [0.0; 3], 1, [0.0; 3], None,
        )],
    }];
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    let mut avatar = Avatar::new(
        agent,
        Presence {
            position: CD_AVATAR_AT,
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity,
            control_flags: 0,
            draw_distance: 255.0,
        },
        false,
        serials(),
    );
    if npc {
        avatar.presence = crate::npc::PresenceType::Npc;
    }
    // 2879's `IsSatOnObject`, which is `Body::sits_on_object` and answers the
    // `object_seat` flag and nothing else (`motion.rs` 943-945). It is set here
    // and not through a sit request: the builder reads the flag alone, and a
    // seat the scene does not know about cannot change what the record says.
    if seated {
        avatar.body.set_object_seat(true);
    }
    scene.presences.insert(agent, avatar);
    scene.characters.insert(
        agent,
        crate::frame::character::CharacterSeat::asked(CD_AVATAR_SEAT, CD_AVATAR_AT, 0),
    );
    let dest_local = scene
        .objects
        .local_id_of_uuid(dest_uuid)
        .expect("the destination part admits");
    (scene, dest_local, agent)
}

/// The collider set one physics update would hand the door: the terrain, which
/// 2908-2909 skips, the avatar's seat, and a local id nothing carries.
const CD_COLLIDERS: [u32; 3] = [0, CD_AVATAR_SEAT, CD_STRANGER_ID];

/// No actor readouts, for the cases below that build an array over a bare
/// scene and no worker. That is the `None` leg of `Scene::actor_states` and
/// the stored-pose fallback every one of them asserts against; the case that
/// witnesses Q928's first finding drives the door over a real worker instead,
/// where the readout is the body's and not the store's.
fn cd_no_actors() -> HashMap<u32, ferroan_physics::ScenePrimState> {
    HashMap::new()
}

/// The one avatar record [`CD_COLLIDERS`] builds, over the bare scene and no
/// worker. Pulled out so the active-group case below can read the same record
/// three times over one scene - before the group record goes in, after it, and
/// after it comes out again - without each read re-deriving the part, the
/// filter and the array.
fn cd_avatar_record(scene: &Scene, dest_local: u32) -> DetectRecord {
    let (dest, _root) = scene
        .objects
        .parts_of(dest_local)
        .expect("the destination part admits");
    let args = scene.create_collider_args(&dest, CD_STAMP, &CD_COLLIDERS, &cd_no_actors());
    let vars = scene.filtered_colliders(&dest, &args);
    vars.get(0)
        .expect("the avatar took the branch and the array holds its record")
        .clone()
}

/// `CreateDetObject(ScenePresence)` (2865-2884) and `Populate`'s avatar branch
/// (Helpers.cs 264-283), the one builder no part case reaches. Three things are
/// proved and each reddens a different line.
///
/// The walk's two skips: id 0 is the terrain and a local id that names neither
/// a part nor a seat is passed over, so the array holds one record and not
/// three.
///
/// The nine fields: the key and the owner are the agent's, the position and the
/// velocity are the presence's and not the struck part's, and the group is the
/// nil uuid because this rig's presence is a viewer and the frame holds no
/// viewer's active group -
/// [docs/found/Q562.md](../../../docs/found/Q562.md) records that divergence,
/// and the NPC leg of the same field has a case of its own below.
///
/// And the type bit, which is where this branch differs from every other: an
/// NPC is stamped `0x20` at 2875 and **not** `DETECT_TYPE_OS_NPC`'s
/// `0x0100_0000`, a flag no sensor-free path reports and one that lies outside
/// the `0x21` mask `Populate` tests at Helpers.cs 264. Stamping the sensor
/// flag here sends every NPC down the part branch, where its key resolves no
/// part and 288 returns the record at the constructor's defaults — a silently
/// empty avatar rather than a wrong one.
#[test]
fn a_struck_avatar_is_a_detected_object_and_a_terrain_id_or_a_stranger_is_not() {
    let (scene, dest_local, agent) = cd_avatar_scene(CD_AVATAR_VEL, false, false);
    let (dest, _root) = scene.objects.parts_of(dest_local).unwrap();

    let args = scene.create_collider_args(&dest, CD_STAMP, &CD_COLLIDERS, &cd_no_actors());
    assert_eq!(
        args.len(),
        1,
        "2908-2909 skips the terrain and 2920 passes over a local id no seat \
         carries, so one of the three is a detected object"
    );

    let vars = scene.filtered_colliders(&dest, &args);
    assert_eq!(vars.len(), 1, "`FilteredColliders` kept the record");
    let record = vars
        .get(0)
        .expect("the array holds the avatar's record")
        .clone();
    assert_eq!(record.key, agent.to_string(), "2869's keyUUID");
    assert_eq!(record.owner, agent.to_string(), "2871's ownerUUID");
    assert_eq!(record.pos, CD_AVATAR_AT, "2872's posVector");
    assert_eq!(record.vel, CD_AVATAR_VEL, "2874's velVector");
    assert_eq!(record.link_number, CD_STAMP, "2877's linkNumber");
    assert_eq!(
        record.group,
        Uuid::nil().to_string(),
        "2876's groupUUID for a viewer: the frame holds no viewer active group, \
         and [`Scene::active_group_of`] answers the nil UUID rather than a guess"
    );
    assert_eq!(
        record.kind,
        DETECT_TYPE_AGENT | DETECT_TYPE_ACTIVE,
        "2875's agent bit with 2882's active bit, which 281-282 of Helpers.cs \
         leaves standing because the type is no longer exactly AGENT"
    );
}

/// The still avatar: 2879's sitting test is false and 2881's velocity test is
/// too, so the type is the bare agent bit and `Populate`'s own `Type == AGENT`
/// test at Helpers.cs 281 adds nothing, the velocity being zero.
#[test]
fn a_struck_avatar_that_is_still_carries_the_bare_agent_bit() {
    let (scene, dest_local, _agent) = cd_avatar_scene([0.0; 3], false, false);
    let (dest, _root) = scene.objects.parts_of(dest_local).unwrap();

    let args = scene.create_collider_args(&dest, CD_STAMP, &CD_COLLIDERS, &cd_no_actors());
    let vars = scene.filtered_colliders(&dest, &args);
    assert_eq!(
        vars.kind(0),
        DETECT_TYPE_AGENT,
        "neither 2880's passive bit nor 2882's active bit is set on an avatar \
         that neither sits nor moves"
    );
}

/// The seated avatar that is nevertheless **moving**, which is the one case
/// that tells 2879's `if` from the same `if` with its `else` taken away: 2881
/// reads a non-zero `velVector` and must still leave 2882's active bit off,
/// because the sitting test answered first. Drop the `else` and the type comes
/// back `AGENT | PASSIVE | ACTIVE`; turn the pair round and it comes back
/// `AGENT | ACTIVE`; and the record's type is the only place either is written
/// down, because the passive bit lies **outside** the `0x21` mask at
/// Helpers.cs 264 — a seated avatar reaches the avatar branch on the agent bit
/// it shares with every other avatar, so the mask cannot be asked which of the
/// two arms 2879-2883 took.
///
/// The velocity is still carried: 2874's `velVector` is copied at 276 whatever
/// the sitting test decided, and 281's `Type == AGENT` is false on a type of
/// five, so nothing re-adds the active bit on the way out either.
#[test]
fn a_seated_avatar_is_typed_passive_and_stays_that_way_while_it_moves() {
    let (scene, dest_local, agent) = cd_avatar_scene(CD_AVATAR_VEL, false, true);
    let (dest, _root) = scene.objects.parts_of(dest_local).unwrap();

    let args = scene.create_collider_args(&dest, CD_STAMP, &CD_COLLIDERS, &cd_no_actors());
    assert_eq!(
        args.len(),
        1,
        "a seated avatar is a collider like any other, and 2920 still passes \
         over the stranger's local id"
    );
    let vars = scene.filtered_colliders(&dest, &args);
    let record = vars
        .get(0)
        .expect("the seated avatar took the avatar branch")
        .clone();
    assert_eq!(
        record.kind,
        DETECT_TYPE_AGENT | DETECT_TYPE_PASSIVE,
        "2879-2880's sitting bit, with 2881's `else if` keeping 2882's active \
         bit off a presence that is moving"
    );
    assert_eq!(
        record.vel, CD_AVATAR_VEL,
        "2874's velVector, which the sitting test skips and 276 copies anyway"
    );
    assert_eq!(record.key, agent.to_string(), "2869's keyUUID");
}

/// The NPC: 2875 stamps `0x20`, the mask's other half, and the record comes
/// back typed rather than empty. This is the case that tells `0x20` from
/// `DETECT_TYPE_OS_NPC`, and it is the reason the branch has a test of its own.
/// The expected type is written as the pin's own literal and not read back out
/// of `COLLISION_NPC_BIT`, which is the constant under test: an expectation
/// built from the constant cannot say the constant is wrong. Measured on this
/// case, with the constant set to `0x21` and the agent bit OR-ed in: the
/// avatar branch's `0x21` mask still admits it, the record still reaches this
/// assertion, and the constant-built expectation matched it where the literal
/// fails, left 35 against right 34. The literal is not the case's only
/// witness. `DETECT_TYPE_OS_NPC` lies outside that mask, so `populate` takes
/// the part branch, the key resolves no part and the record comes back at the
/// constructor's defaults - which reddens an expectation of either shape, and
/// `docs/found/Q928.md` records that mutation as the one this row made.
#[test]
fn a_struck_npc_is_typed_by_the_collision_bit_and_not_by_the_sensor_flag() {
    let (scene, dest_local, agent) = cd_avatar_scene(CD_AVATAR_VEL, true, false);
    let (dest, _root) = scene.objects.parts_of(dest_local).unwrap();

    let args = scene.create_collider_args(&dest, CD_STAMP, &CD_COLLIDERS, &cd_no_actors());
    assert_eq!(args.len(), 1, "the NPC is a collider like any other");
    let vars = scene.filtered_colliders(&dest, &args);
    let record = vars.get(0).expect("the NPC took the avatar branch").clone();
    assert_eq!(
        record.kind,
        0x20 | DETECT_TYPE_ACTIVE,
        "2875's `av.IsNPC ? 0x20 : 0x1` as the pin writes it, a literal and not \
         the crate's `COLLISION_NPC_BIT`, which 2882 ORs the active bit into \
         because the type is not exactly AGENT"
    );
    assert_eq!(record.key, agent.to_string());
    assert_ne!(
        record.kind, DETECT_TYPE_AGENT,
        "an NPC is not typed as an agent"
    );
}

/// A collider part that holds a script, and one that holds the same script with
/// the physics flag on. `Populate`'s part branch (Helpers.cs 303-316) walks the
/// group's parts and asks each row's inventory type, and the root's `Physics`
/// flag then decides between the two arms at 310-313: `ACTIVE | SCRIPTED` for a
/// physical root and `SCRIPTED` OR-ed into whatever the velocity test left for
/// any other. Both colliders are still, so the velocity test answers `PASSIVE`
/// on both and the flag is the only difference the two records carry.
const CD_SCRIPTED_UUID: u128 = 0x928_0031;
const CD_PHYSICAL_UUID: u128 = 0x928_0032;
const CD_SCRIPTED_ITEM: u128 = 0x928_0131;
const CD_PHYSICAL_ITEM: u128 = 0x928_0132;
const CD_SCRIPTED_AT: [f32; 3] = [64.0, 8.0, 12.5];
const CD_PHYSICAL_AT: [f32; 3] = [-64.0, 8.0, 12.5];

/// `DetectParams.Populate`'s `ContainsScripts` walk, the arm no part-driven case
/// above reaches: every collider in the four cases holds no script row, so the
/// `SCRIPTED` bit was never set on a record any script read.
#[test]
fn a_scripted_collider_carries_the_scripted_bit_and_a_physical_root_an_active_one() {
    let dest_uuid = Uuid::from_u128(CD_ROOT_UUID);
    let scripted = Uuid::from_u128(CD_SCRIPTED_UUID);
    let physical = Uuid::from_u128(CD_PHYSICAL_UUID);
    let plain = cd_part(
        scripted,
        "scripted",
        CD_SCRIPTED_AT,
        [0.0; 3],
        1,
        [0.0; 3],
        Some(Uuid::from_u128(CD_SCRIPTED_ITEM)),
    );
    let mut heavy = cd_part(
        physical,
        "physical",
        CD_PHYSICAL_AT,
        [0.0; 3],
        1,
        [0.0; 3],
        Some(Uuid::from_u128(CD_PHYSICAL_ITEM)),
    );
    heavy.flags |= crate::prim_flags::PHYSICS;
    let groups = vec![
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cd_part(
                dest_uuid, "Prim", CD_PRIM_AT, [0.0; 3], 1, [0.0; 3], None,
            )],
        },
        // Each collider its own group: `Populate` reads the flag off the group's
        // root (`parts_of`'s second half), and two parts in one group share it,
        // which would make the pair differ in nothing but their names.
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![plain],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![heavy],
        },
    ];
    let scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    let dest_local = scene
        .objects
        .local_id_of_uuid(dest_uuid)
        .expect("the destination part admits");
    let scripted_local = scene
        .objects
        .local_id_of_uuid(scripted)
        .expect("the scripted collider admits");
    let physical_local = scene
        .objects
        .local_id_of_uuid(physical)
        .expect("the physical collider admits");
    let (dest, _root) = scene.objects.parts_of(dest_local).unwrap();

    let args = scene.create_collider_args(
        &dest,
        CD_STAMP,
        &[scripted_local, physical_local],
        &cd_no_actors(),
    );
    assert_eq!(args.len(), 2, "neither collider is filtered");
    let vars = scene.filtered_colliders(&dest, &args);
    assert_eq!(vars.len(), 2);
    assert_eq!(
        vars.kind(0),
        DETECT_TYPE_PASSIVE | DETECT_TYPE_SCRIPTED,
        "Helpers.cs 313: a still collider in a group whose parts hold a script, \
         under a root that is not physical"
    );
    assert_eq!(
        vars.kind(1),
        DETECT_TYPE_ACTIVE | DETECT_TYPE_SCRIPTED,
        "Helpers.cs 311: the same collider under a root whose `Physics` flag is \
         set, which the pin's own comment reads as active also when it has \
         scripts in run state"
    );
    assert_eq!(
        vars.name(0),
        "scripted",
        "the record carries the collider's own name"
    );
}

// ── The collider list's bound ────────────────────────────────────────────────

/// `n` distinct local ids the rig's store resolves none of, which is the shape
/// a delivery's list has once the parts it named have left, and the shape the
/// bound counts: ids, not records.
fn cd_colliders(n: usize) -> Vec<u32> {
    (1_000u32..).take(n).collect()
}

/// The cap the door charges, named here rather than spelled so a change to it
/// moves both cases below and reddens neither for the wrong reason.
const CD_CAP: usize = crate::frame::scene_collision_detect::COLLIDER_LIST_CAP;

/// A collider list one id past [`CD_CAP`] is refused at the door with the
/// frame's own typed error and reported once on `physics.collider-list`.
///
/// The bound is Ferroan's and not the pin's — `CreateColliderArgs`
/// (`SceneObjectPart.cs` 2903-2933 at Pin10 `7dbaf74dd6`) walks every id it is
/// handed and `AddCollider` (`PhysicsActor.cs` 137-155 at Pin9
/// `41f18f983b`) grows the list without a ceiling — so what this case holds is
/// that the refusal is the door's, that it carries an error the caller can
/// match, and that it leaves one readout and not two: the walk downstream runs
/// twice on one list and `script.object-post-detect` would report again at the
/// script thread if the list reached it.
///
/// The mutation this reddens is the check itself. Lift `observed > configured`
/// in `TerrainFrame::collision_events` and the call answers `Ok`, the
/// `expect_err` below panics, and the counter does not move.
#[test]
fn a_collider_list_past_the_cap_is_refused_at_the_door_and_reported() {
    let _lock = crate::parcels::limits_lock();
    let frame = cd_frame();
    let (_root, child, _box_id, _crate_id) = cd_ids(&frame);
    let before = crate::parcels::limit_hits(ferroan_diag::PHYSICS_COLLIDER_LIST, "refuse");

    let error = frame
        .collision_events(ObjectEvent::CollisionStart, child, cd_colliders(CD_CAP + 1))
        .expect_err("a list one id past the cap is refused at the door");
    assert!(
        matches!(error, TerrainError::ColliderList),
        "the refusal is the door's own typed variant, got {error:?}"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::PHYSICS_COLLIDER_LIST, "refuse") - before,
        1,
        "the over-long list reported the refusal on its own id, once and not once per walk"
    );
}

/// The control: a list **at** the cap is inside the bound, is accepted and
/// reports nothing. Without it the case above would pass on a door that
/// refused every list, which is the mutation a cap of zero would make.
#[test]
fn a_collider_list_at_the_cap_is_accepted_and_reports_nothing() {
    let _lock = crate::parcels::limits_lock();
    let frame = cd_frame();
    let (_root, child, _box_id, _crate_id) = cd_ids(&frame);
    let before = crate::parcels::limit_hits(ferroan_diag::PHYSICS_COLLIDER_LIST, "refuse");

    frame
        .collision_events(ObjectEvent::CollisionStart, child, cd_colliders(CD_CAP))
        .expect("a list at the cap is inside the bound");
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::PHYSICS_COLLIDER_LIST, "refuse"),
        before,
        "a list at the cap reported nothing"
    );
}

// ── The actor's own values ───────────────────────────────────────────────────

/// Where the falling box is placed: the region's middle, 15 m over the terrain
/// the rig below lays, which is the place the review's probe read height 40
/// from.
const CD_FALL_AT: [f32; 3] = [128.0, 128.0, 40.0];

/// The terrain under it, in metres, as [`move_hover_buoyancy`]'s rig lays it.
const CD_FALL_GROUND: f32 = 25.0;

/// Twelve heartbeats of 1/11 s, the count the review's probe stepped before it
/// read the actor at 34.127598 and −10.580681 against the store's 40 and 0.
const CD_FALL_BEATS: u32 = 12;

/// The falling box's group id, which `named_group` also writes as its part's
/// uuid: a one-part group, so its root is the collider the array is built for.
/// Its owner is separate from the rig's box and crate, so a failure names the
/// part it came from.
const CD_FALL_BOX: u128 = 0x928_A002;
const CD_FALL_OWNER: u128 = 0x928_0093;

/// The second box, 6 m west of the first: the same one-metre shape at the same
/// height, **non-physical**, and carrying a stored velocity of its own.
///
/// It is the state every other case in this file is in, and the one
/// `SceneObjectPart.Velocity`'s `IsPhysical` gate (1055) exists for. The worker
/// holds a static body for it, whose retained motion is the zero the placement
/// left, so a record that took the velocity off the actor without the gate would
/// report a moving box as passive and drop the figure the pin returns. The
/// velocity is not the rig's `CD_BOX_VEL` so that a failure names which of the
/// two boxes answered.
const CD_STILL_BOX: u128 = 0x928_A003;
const CD_STILL_AT: [f32; 3] = [134.0, 128.0, 40.0];
const CD_STILL_VEL: [f32; 3] = [2.25, -1.5, 0.75];

/// The rig's worker, the scene that owns the placed parts, and the three local
/// ids the cases below read: the falling box, the still box and the struck part.
struct CdFallRig {
    physics: Physics,
    scene: Scene,
    falling: u32,
    still: u32,
    struck: u32,
}

impl CdFallRig {
    /// One part's whole state out of the worker, as `AccelRig::state` in
    /// [`acceleration_worker`] reads it.
    fn state(&self, local: u32) -> ferroan_physics::ScenePrimState {
        self.physics
            .scene_prim_state(local)
            .expect("the prim readout")
            .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {local}"))
    }

    /// The detect array `colliders` answers for the struck part over a readout
    /// the seam was handed.
    fn records_over(
        &self,
        colliders: &[u32],
        actors: &HashMap<u32, ferroan_physics::ScenePrimState>,
    ) -> DetectVars {
        let (dest, _root) = self
            .scene
            .objects
            .parts_of(self.struck)
            .expect("the struck part admits");
        let args = self
            .scene
            .create_collider_args(&dest, CD_STAMP, colliders, actors);
        self.scene.filtered_colliders(&dest, &args)
    }

    /// The same array over the one batched read [`Scene::actor_states`] makes of
    /// the worker - the door's own path and not a hand-built list, so the batch
    /// is what is under test.
    fn records(&self, colliders: &[u32]) -> DetectVars {
        let actors = self.scene.actor_states(colliders, Some(&self.physics));
        self.records_over(colliders, &actors)
    }
}

/// One physical box over a real worker, a non-physical one beside it and a
/// struck part beside those, the scene synced onto the worker and the worker
/// stepped [`CD_FALL_BEATS`] times.
///
/// This is the rig Q928's first finding needs and no other case here can be:
/// the store's pose and the actor's part company the moment a body moves, and
/// only a worker lets the two be read side by side. Stepping is off
/// (`PhysicsStepRate = 0`) so every heartbeat is exactly one backend step and
/// the fall is deterministic, as [`acceleration_worker`]'s rig makes the same
/// bargain, and both boxes stand where that one's does - the identity rotation,
/// link number 1 - for the same reason.
///
/// **The `Physics` bit is the whole rig.** Without it the worker places a static
/// body, `prim_state` answers the retained motion the placement left at zero and
/// the box never falls; every other case in this file is in that state, and it
/// is why their stored velocities are the answer 1055 gives them.
fn cd_falling_box() -> CdFallRig {
    let config = Config::parse(
        "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses");
    let physics = Physics::start(&config, 1.0 / 11.0).expect("the worker starts");
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics
        .set_scene_terrain(&vec![CD_FALL_GROUND; cells])
        .expect("the terrain is laid");
    let mut falling_group = box_group(CD_FALL_BOX, Uuid::from_u128(CD_FALL_OWNER), CD_FALL_AT);
    // The three lines `accel_group` in `acceleration_worker.rs` writes for the
    // box it drops: the `Physics` bit, which is what makes the body dynamic and
    // the fall happen, the identity rotation a null quaternion would not give a
    // body, and the root's own link number.
    falling_group.parts[0].flags |= crate::prim_flags::PHYSICS;
    falling_group.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    falling_group.parts[0].link_num = 1;
    // The same box without the bit, and with the velocity 1055 hands back for it.
    let mut still_group = box_group(CD_STILL_BOX, Uuid::from_u128(CD_FALL_OWNER), CD_STILL_AT);
    still_group.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    still_group.parts[0].link_num = 1;
    still_group.parts[0].velocity = CD_STILL_VEL;
    let struck = ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![cd_part(
            Uuid::from_u128(CD_ROOT_UUID),
            "Prim",
            [120.0, 128.0, CD_FALL_AT[2]],
            [0.0; 3],
            1,
            [0.0; 3],
            None,
        )],
    };
    let mut scene = object_scene(
        vec![falling_group, still_group, struck],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    sync_prim_bodies(&physics, &mut scene, true);
    // `root_of_uuid` finds the physics root whose part carries the id, so each of
    // these both names its box and proves the worker placed a body for it.
    let falling = root_of_uuid(&scene, CD_FALL_BOX);
    let still = root_of_uuid(&scene, CD_STILL_BOX);
    let struck_id = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CD_ROOT_UUID))
        .expect("the struck part admits");
    for _ in 0..CD_FALL_BEATS {
        let stepped = physics
            .heartbeat(1.0 / 11.0)
            .expect("the worker takes the heartbeat");
        assert_eq!(stepped.count, 1, "rate 0 is one step per heartbeat");
    }
    CdFallRig {
        physics,
        scene,
        falling,
        still,
        struck: struck_id,
    }
}

/// `CreateDetObject`'s three motion getters read the actor live —
/// `SceneObjectPart.cs` 882 (`AbsolutePosition`), 1007 (`GetWorldRotation`) and
/// 1055 (`Velocity`, gated on `actor.IsPhysical`) at Pin10 `7dbaf74dd6`. The
/// first two fall back to the stored field only when the actor is null; the
/// third falls back when the actor is null **or** the part is not physical.
/// Q928's first finding read the store unconditionally, so after twelve steps a
/// falling box's record still gave height 40 and vertical velocity 0 where its
/// actor gave 34.127598 and −10.580681, and `Populate`'s velocity test at
/// Helpers.cs 295-298 typed the moving collider `PASSIVE` on the strength of it.
///
/// Four things are proved and each reddens a different line. The record's
/// position and velocity are the actor's and not the store's, the record read
/// through the rig's own batched read so the batch is under test and not
/// bypassed, and the expected pair read off the worker directly so that the
/// comparison is not the code against itself. The box really fell, so the two
/// are not equal to the placed values and the equality below is not a
/// coincidence of a body that never moved. The type bit
/// follows the actor's velocity: `ACTIVE`, which is the review's "this also
/// makes an unscripted moving collider read as passive", reddened by a record
/// built over the stored zero. And 1055's gate is applied: the non-physical box
/// beside it, whose actor answers a static body's zero, still reports the stored
/// velocity the pin returns for it - reddened by a record that took the readout's
/// velocity without asking which of the two rules 1055 writes.
#[test]
fn a_falling_collider_reports_its_actors_position_and_velocity() {
    let rig = cd_falling_box();

    let stored = rig
        .scene
        .objects
        .part_pose(rig.falling)
        .expect("the store holds the placed box")
        .world_position;
    assert_eq!(
        stored, CD_FALL_AT,
        "the store kept the placement: it is the stale answer the finding read"
    );

    let actors = rig.scene.actor_states(&[rig.falling], Some(&rig.physics));
    assert_eq!(
        actors.len(),
        1,
        "the worker answers one state for the one body it holds"
    );
    let state = actors
        .get(&rig.falling)
        .copied()
        .expect("the box's own local id keys it");
    let dropped = CD_FALL_AT[2] - state.position[2];
    assert!(
        (1.0..9.0).contains(&dropped) && state.velocity[2] < 0.0,
        "the box dropped {dropped} m in {} heartbeats of 1/11 s, is still in the \
         air over the terrain at {} and is falling at {} in z, so the actor and \
         the store have parted company and the case below is not vacuous. Free \
         fall under the region's -9.80665 (`jolt_config.rs` 185) covers 5.8 m of \
         that window in 1.09 s; the review's probe read 34.127598 and \
         -10.580681 here, which is inside it and is cited and not copied",
        CD_FALL_BEATS,
        state.position[2],
        state.velocity[2]
    );

    // The expected pair is read off the worker itself and not out of `actors`:
    // `det_object_part` is fed by this same `actor_states`, so an expectation
    // taken from it would compare the code under test with itself, and would
    // stay green over an `actor_states` answering anything at all. `Rig::state`
    // is the second reader, `Physics::scene_prim_state` called directly, and it
    // is the one the still-box leg below already compares against. The record
    // still rides the batched read, because `rig.records` is what asks for it,
    // so the batch stays under test rather than bypassed.
    let actor = rig.state(rig.falling);
    let vars = rig.records(&[rig.falling]);
    assert_eq!(vars.len(), 1, "the box is a collider like any other");
    let record = vars.get(0).expect("the box took the part branch");
    assert_eq!(
        record.pos, actor.position,
        "2855's AbsolutePosition, off the actor and not off the store"
    );
    assert_eq!(
        record.vel, actor.velocity,
        "2857's Velocity, off the actor, whose IsPhysical gate 1055 opens for a \
         body the region placed"
    );
    assert_ne!(
        record.pos[2], stored[2],
        "the record did not answer the stored pose"
    );
    assert_eq!(
        record.kind, DETECT_TYPE_ACTIVE,
        "Helpers.cs 295-298 types the record off the collider's own velocity, \
         which is now the actor's and not the store's zero"
    );

    // 1055's gate, and the reason the rig carries a second box. One round trip
    // answers the pair, so the batch is the door's own and not two reads.
    let pair = rig
        .scene
        .actor_states(&[rig.falling, rig.still], Some(&rig.physics));
    assert_eq!(pair.len(), 2, "one post answers the whole list");
    let still_state = rig.state(rig.still);
    assert!(
        !still_state.physical,
        "the still box carries no Physics bit, so its actor's IsPhysical is clear \
         and 1055 hands back the part's own m_velocity"
    );
    assert_eq!(
        still_state.velocity, [0.0; 3],
        "and the static body's retained motion is the zero the placement left, \
         which is the figure an ungated read would have reported for it"
    );
    let vars = rig.records(&[rig.still]);
    assert_eq!(vars.len(), 1, "the still box is a collider like any other");
    let record = vars.get(0).expect("the still box took the part branch");
    assert_eq!(
        record.vel, CD_STILL_VEL,
        "1055's non-physical arm: the stored velocity, and not the static body's \
         zero - the gate is what stands between the two"
    );
    assert_eq!(
        record.pos, still_state.position,
        "882 carries no physicality gate, so the pose is the actor's either way"
    );
    assert_eq!(
        record.kind, DETECT_TYPE_ACTIVE,
        "and Populate types the record off the velocity the gate handed back"
    );

    // The actorless leg, retained as the finding asked: a collider the worker
    // holds no body for answers the pin's null `PhysActor`, whose three getters
    // fall back to the stored field. `None` is the same answer from the other
    // side - a post a test applied with no worker - and both leave the stored
    // pose and velocity standing.
    let none = rig.scene.actor_states(&[rig.falling], None);
    assert!(none.is_empty(), "no worker answers no readout");
    let vars = rig.records_over(&[rig.falling], &none);
    assert_eq!(
        vars.len(),
        1,
        "and the collider is still added, as 2861 does, with no actor to read"
    );
    let record = vars.get(0).expect("the box took the part branch");
    assert_eq!(
        record.pos, stored,
        "1055's null-actor fallback: the stored pose, and not a guess"
    );
    assert_eq!(
        record.kind, DETECT_TYPE_PASSIVE,
        "and the stored zero velocity"
    );
}

// ── The active group ─────────────────────────────────────────────────────────

/// 2876's `groupUUID`, captured at event time (Q928's fourth finding). The pin
/// takes the presence's controlling client's active group —
/// `LSLSystemAPI.cs` 5233 — and `llDetectedGroup` (5225-5245) compares it with
/// the host's own group at 5228, so a same-group host is told 0 where Pin10
/// tells 1 unless the record carries it. Storing the nil UUID for every avatar
/// made that comparison answer 0 for every collider.
///
/// The frame holds one of the two the pin reads. `NpcRecord.active_group_id` is
/// here, written from the create input at `frame.rs` 20479, and
/// [`Scene::active_group_of`] answers it; a viewer's active group is not in the
/// frame at all - the region layer holds it
/// (`crates/ferroan-region/src/simulation_client.rs` 320) and no inbound post
/// carries it down, which is the divergence
/// [docs/found/Q562.md](../../../docs/found/Q562.md) records. So this case
/// witnesses the NPC leg and the viewer leg's honest nil, and the pair is what
/// tells the two apart: the same presence, the same scene, the record put in and
/// taken out again.
#[test]
fn a_collider_record_carries_the_presence_s_active_group_at_event_time() {
    let (mut scene, dest_local, agent) = cd_avatar_scene(CD_AVATAR_VEL, true, false);
    let group = Uuid::from_u128(0x928_0031);

    let before = cd_avatar_record(&scene, dest_local);
    assert_eq!(
        before.group,
        Uuid::nil().to_string(),
        "no record in the frame: the nil UUID is this frame's honest answer for \
         a presence it holds no group for, and not a placeholder for one"
    );

    scene.npcs.insert(
        agent,
        crate::npc::NpcRecord {
            first_name: "Probe".to_owned(),
            last_name: "Npc".to_owned(),
            owner: agent,
            sense_as_agent: true,
            born_ms: 0,
            circuit_code: 0,
            active_group_id: group,
            profile_about: String::new(),
            profile_image: Uuid::nil(),
        },
    );

    let after = cd_avatar_record(&scene, dest_local);
    assert_eq!(
        after.group,
        group.to_string(),
        "2876's groupUUID, read at event time off the frame's own answer for \
         this presence, which 5233 captures and 5228 compares with the host's"
    );
    assert_eq!(
        after.kind,
        0x20 | DETECT_TYPE_ACTIVE,
        "the record's other fields are untouched by the read"
    );
    assert_eq!(after.pos, CD_AVATAR_AT, "2872's posVector still");
    assert_eq!(after.vel, CD_AVATAR_VEL, "2874's velVector still");

    scene.npcs.remove(&agent);
    assert_eq!(
        cd_avatar_record(&scene, dest_local).group,
        Uuid::nil().to_string(),
        "and taken out again, the same presence answers nil: the read is of the \
         frame's state at event time and not of anything stored in the record"
    );
}
