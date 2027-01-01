// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q841 (P4.20c), end to end through the real inbound path: the end of an
//! object ends its scripts.
//!
//! The pin's route is `DeRezObjects` (`Scene.cs` 2962-3030 at Pin10
//! `7dbaf74dd6`) into `DeleteToInventory`'s `DeleteGroupFromScene`
//! (`AsyncSceneObjectGroupDeleter.cs` 84-88), which calls
//! `Scene.DeleteSceneObject`, and that walks the group's parts into
//! `SceneObjectPartInventory.RemoveScriptInstance` and
//! `EventManager.TriggerRemoveScript`. Ferroan joins the end at the one place
//! every departure passes — `StoredScene::remove_group` — and the frame
//! drains what the store recorded on its own thread, so the frame never waits
//! for the script thread (`frame/script_ends.rs`).
//!
//! What the run drives is the viewer's own message. One agent is attached with
//! delete rights over two one-part groups; each part holds one script that
//! says its own line every 250 ms through `llSetTimerEvent` and `timer`. The
//! three legs are `derez_delete` with the trash setting off, `derez_take`
//! without a copy, and `derez_take` with a copy — the same three the
//! `DeRezDelete` and `DeRezTake` inbound messages raise.
//!
//! The fourth run drives the same delete over a linkset holding more script
//! rows than `MAX_PENDING_SCRIPT_ENDS`, with one speaker in the root's first
//! row and one in the child's last, and asks whether both end. The thread here
//! takes commands, so the batch is not refused; what the run reaches is the
//! drain's other route past the figure, where the ends go as one retirement debt
//! and the script thread's own pass — which reads that debt at the top of every
//! pass and costs no slot of the queue — carries every row's end instead of an
//! itemised post.
//!
//! The verdicts, and what a wrong implementation does instead:
//!
//! - delete and take: the script thread's own record of the session — read
//!   back through [`TerrainFrame::script_session_state`], which the frame
//!   answers from the thread's held sessions — drops the item, and then no
//!   more of that object's line is said over a window six times its period.
//!   The neighbour in the same frame keeps saying its own line and keeps its
//!   session, so a drain that ended every script, or one that ended the wrong
//!   object's, is red here too.
//! - take copy: the object goes on saying its line across the window and the
//!   thread still holds its session, as the pin's `TakeCopy` leaves the prim
//!   and its scripts in the scene (`Scene.cs` 35939's `action != TakeCopy`
//!   guard on Ferroan's side, `DeleteGroupFromScene` on the pin's). The
//!   departure is read a second way as well, off the frame's take channel: the
//!   job it admitted carries `TakeCopy` and the subject's root uuid, where a
//!   departure the frame never admitted leaves the channel empty. Without that
//!   second reading the leg passes on a derez that did nothing, because a prim
//!   that was never touched stays, a session that was never released is held and
//!   a script that was never told to stop keeps saying its line — and the
//!   viewer's alert list is silent in all three cases.
//! - with the record call dropped from `remove_group`, the first two legs'
//!   sessions never drop and the run fails on the bound; the window behind
//!   that bound would carry the object's line still, which is the say witness
//!   the bound stands in for.
//! - the crowd run: both of its speakers end. A record side that capped a
//!   departure's batch ends the early rows and leaves the late one — the row
//!   past the figure — held by the thread and still saying its line, which is
//!   the fault a cap at record time caused.
//!
//! What the take copy is compared against, and where the retained copy's is. A
//! take copy raises no unload on either side — the guard above is why — so neither
//! of the pin's two `DoUnload` arms is reached and there is no row for the pin to
//! write or delete over this leg. The recording that does exist for the retained
//! copy is `departing-group-save` and `retained-copy-restores` in
//! `fixtures/script-oracle/script-state-at-stop.txt`, and they are the *save*
//! arm's: an item left in a departing group, its row written at the unload, and
//! the same item rezzed again restoring instead of restarting. Those two sections
//! are compared in `crates/ferroan-scene/src/frame/tests/script_end_store_arms.rs`,
//! which reads them against Ferroan's `item_left_its_prim` and the entry the drain
//! leaves; the write itself is P4.22's (Q274 puts no script state in object XML
//! leaving the region), so no run here can yet witness a Ferroan retained copy
//! restoring.
//!
//! What this leg has, and until this round had not, is the seventh section of that
//! same recording: `take-copy-keeps-script`, a viewer's take copy of the object
//! whose script is running with the original left in the scene, and what the
//! original does after the copy. `a_taken_copy_is_read_against_the_pins_recording`
//! at the end of this file runs `Leg::TakeCopy` and reads every fact that section
//! states against the run: two on the same instrument the pin reads them with, four
//! on the counterpart Ferroan has where the pin has another, and six the run cannot
//! read, each named with its reason. The digest test in `ferroan-scripting` refuses
//! a fixture whose bytes have moved without its digest, and the comparison's own
//! census of keys reddens on a fact the set grows that this run has not answered.
//!
//! Nothing here calls the inner function. The departure rides the frame's
//! inbound queue and the end rides the store's queue into the frame's own
//! drain, which is the production path from the viewer's message to the last
//! event the script thread runs.

use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, DerezAction, EngineLayout, GodController, INV_TYPE_LSL,
    InventoryItem, ObjectGroup, ObjectPart, Presence, RegionNote, RegionScriptItem,
    RegionScriptOutcome, RegionSink, TakeJob, TerrainFrame, ViewerLink, blank_part,
};
use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_ALL_EFFECTIVE};
use tokio::sync::mpsc::error::TryRecvError;
use uuid::Uuid;

/// The script's own timer period in seconds: 250 ms, so the windows below —
/// six periods of silence, and three lines of speech — are 1500 ms and 750 ms.
const TICK_SECONDS: f32 = 0.25;

/// How many of an object's own lines the run waits for before it departs the
/// object: three periods is the object proved to be speaking on its own
/// timer, not to have said one line at start.
const TICKS_BEFORE: usize = 3;

/// The window held over a departed object. Six periods: a script that was
/// going to speak again has spoken six times inside it.
const SILENCE_WINDOW: Duration = Duration::from_millis(1500);

/// The bound on the frame's read of the script thread's held sessions. The
/// end rides the store's queue into the frame's drain and then the thread's
/// command queue, so it lands inside one or two frame iterations; the bound
/// carries a loaded host with room, as the other region runs' waits do.
const END_BOUND: Duration = Duration::from_secs(10);

/// The bound on the two speakers starting.
const START_BOUND: Duration = Duration::from_secs(30);

/// The settle after the session dropped: notes the thread already produced
/// are still in flight over the sink's channel, and the window below must
/// not count one of them as a line said after the end.
const SETTLE: Duration = Duration::from_millis(400);

/// The run's ids, in the row's own 0x841 block, so no two runs in the tree
/// share one.
const AGENT: u128 = 0x841_000A;
const SUBJECT_ITEM: u128 = 0x841_0201;
const SUBJECT_ASSET: u128 = 0x841_0301;
const NEIGHBOUR_ITEM: u128 = 0x841_0202;
const NEIGHBOUR_ASSET: u128 = 0x841_0302;
const SUBJECT_UUID: u128 = 0x841_0401;
const NEIGHBOUR_UUID: u128 = 0x841_0402;
const PRIM_OWNER: u128 = 0x841_000A;
const SUBJECT_AT: [f32; 3] = [128.0, 130.0, 25.0];
const NEIGHBOUR_AT: [f32; 3] = [132.0, 130.0, 25.0];
const AGENT_AT: [f32; 3] = [128.0, 128.0, 25.0];

/// The second run's ids, in the row's own 0x841 block and past the first
/// run's, so no two runs in the tree share one. Its agent owns the linkset, as
/// the first run's does, because `DeleteRights::default()` carries no god,
/// group or friend power and the delete answers `own`.
const CROWD_AGENT: u128 = 0x841_000B;
const CROWD_ROOT_UUID: u128 = 0x841_0501;
const CROWD_CHILD_UUID: u128 = 0x841_0502;
const CROWD_EARLY_ITEM: u128 = 0x841_0503;
const CROWD_EARLY_ASSET: u128 = 0x841_0504;
const CROWD_LATE_ITEM: u128 = 0x841_0505;
const CROWD_LATE_ASSET: u128 = 0x841_0506;
/// The bases of the rows the region never starts, so the linkset's seventy-odd
/// rows share no uuid with the two it starts or with the first run's.
const CROWD_INERT_ITEM: u128 = 0x841_0600;
const CROWD_INERT_ASSET: u128 = 0x841_0700;
const CROWD_AT: [f32; 3] = [140.0, 130.0, 25.0];
const CROWD_CHILD_AT: [f32; 3] = [141.5, 130.0, 25.0];

/// The lines the second run's two speakers say, each its own so neither can
/// stand in for the other.
const CROWD_EARLY_LINE: &str = "kappa";
const CROWD_LATE_LINE: &str = "lambda";

/// The LSL rows the root holds that the region never starts. More than
/// `MAX_PENDING_SCRIPT_ENDS` — 64, at `crates/ferroan-scene/src/stored_scene.rs`,
/// a readout figure and not a bound — so the group's walk, which answers the
/// live parts root first and the rows of each part in order, puts the child's
/// row past the figure a record side would have truncated at.
const CROWD_INERT_ROWS: usize = 70;

/// The subject's own line and the neighbour's: every assertion counts one of
/// them, so the two objects cannot stand in for each other.
const SUBJECT_LINE: &str = "alpha";
const NEIGHBOUR_LINE: &str = "omega";

/// The debug channel the pin routes a script's shout on (`SlConst.cs` 77).
const DEBUG_CHANNEL: i32 = 2147483647;

/// The leg under test.
#[derive(Clone, Copy)]
enum Leg {
    /// `DeRezDelete` with the trash setting off: the plain delete removes the
    /// group without a copy.
    Delete,
    /// `DeRezTake` without a copy: the group leaves as `DeleteGroupFromScene`
    /// removes it.
    Take,
    /// `DeRezTake` with a copy: the prim stays in the scene.
    TakeCopy,
}

impl Leg {
    fn name(self) -> &'static str {
        match self {
            Leg::Delete => "a deleted object",
            Leg::Take => "a taken object",
            Leg::TakeCopy => "a taken copy",
        }
    }
}

/// The script: say its own line every period, and nothing else. No listen, no
/// event, no sleep — the run's only moving part is the timer.
fn speaker(line: &str) -> String {
    format!(
        "default\n{{\n    state_entry()\n    {{\n        llSetTimerEvent({TICK_SECONDS});\n    }}\n\
         \n    timer()\n    {{\n        llSay(0, \"{line}\");\n    }}\n}}\n"
    )
}

/// One LSL row of a placed prim. `running` carries the flag the start door
/// re-reads off the stored item and answers `Stopped` on when it is false, so
/// a row the region never started is built with it false and is not anyone's
/// subject.
fn lsl_row(item: u128, asset: u128, running: bool) -> InventoryItem {
    InventoryItem {
        item_id: Uuid::from_u128(item),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::from_u128(asset),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: ASSET_TYPE_LSL_TEXT,
        name: "script".to_owned(),
        description: String::new(),
        creation_date: 0,
        creator_id: Uuid::nil().to_string(),
        xml_creator_data: None,
        owner_id: Uuid::nil(),
        last_owner_id: Uuid::nil(),
        group_id: Uuid::nil(),
        next_permissions: PERM_ALL_EFFECTIVE,
        current_permissions: PERM_ALL_EFFECTIVE,
        base_permissions: PERM_ALL_EFFECTIVE,
        everyone_permissions: PERM_ALL_EFFECTIVE,
        group_permissions: PERM_ALL_EFFECTIVE,
        flags: 0,
        experience_id: Uuid::nil(),
        running,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        // Q897 (P5.103a) added the row to `InventoryItem` for the pin's
        // `item.OwnerChanged` (`SceneObjectPartInventory.cs` 254), which a
        // restore never carries and a resume clears. A row this test places has
        // had no owner change, so it is `false` here as `blank_item` builds it,
        // and the group-wide resume `RezNewScript` runs finds nothing owed.
        owner_changed: false,
    }
}

/// The placed prim the runs' scripts rezz into, as the region's own tests build
/// theirs: the owner, the default shape, no scale, the run's name and UUID, at
/// the run's position with an identity rotation and no velocity, and `items` as
/// its contents.
///
/// The masks are the copyable object's, not `blank_part`'s zeros: the owner's
/// and the base masks carry the effective bits and the item's own permissions
/// carry them too, because `LinksetPermissions::from_parts` intersects every
/// non-landmark inventory row's `current_permissions` into the owner's mask.
/// With zeros the owner's effective mask has no `PERM_COPY`, `can_copy`
/// refuses, and a take copy is denied by `ActionPermissions::allows` — which
/// leaves the prim in the scene exactly as an admitted one does, so the leg
/// would pass on a refusal. `Take` and `Delete` answer `own` before the mask is
/// read, so only the copy leg needs them.
fn placed_part(
    uuid: u128,
    owner: u128,
    at: [f32; 3],
    name: &str,
    items: Vec<InventoryItem>,
) -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = Uuid::from_u128(owner);
    part.name = name.to_owned();
    part.group_position = at;
    part.velocity = [0.0; 3];
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.owner_mask = PERM_ALL_AND_EXPORT;
    part.base_mask = PERM_ALL_AND_EXPORT;
    part.next_owner_mask = PERM_ALL_EFFECTIVE;
    part.items = items;
    part
}

/// The placed prim a speaker rezzes into: one running LSL item, owned by the
/// first run's agent.
fn scripted_part(uuid: u128, item: u128, asset: u128, at: [f32; 3], name: &str) -> ObjectPart {
    placed_part(uuid, PRIM_OWNER, at, name, vec![lsl_row(item, asset, true)])
}

/// The frame: the two groups, side by side, and nothing else. The script
/// thread and its runtime come with the frame's own construction.
fn two_speaker_frame() -> Arc<TerrainFrame> {
    Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![scripted_part(
                        SUBJECT_UUID,
                        SUBJECT_ITEM,
                        SUBJECT_ASSET,
                        SUBJECT_AT,
                        "Subject",
                    )],
                },
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![scripted_part(
                        NEIGHBOUR_UUID,
                        NEIGHBOUR_ITEM,
                        NEIGHBOUR_ASSET,
                        NEIGHBOUR_AT,
                        "Neighbour",
                    )],
                },
            ]),
            None,
        )
        .unwrap(),
    )
}

/// The second run's frame: one two-part linkset and nothing else. The root
/// holds the early speaker in its first row and `CROWD_INERT_ROWS` rows the
/// region never starts, and the child holds the late speaker. The group's walk
/// answers the live parts root first (`StoredScene::group_parts`) and the rows
/// of each part in order, so the late speaker's row is the last in it and sits
/// past `MAX_PENDING_SCRIPT_ENDS`, while the early speaker's is the first.
fn crowd_frame() -> Arc<TerrainFrame> {
    let mut root_rows = vec![lsl_row(CROWD_EARLY_ITEM, CROWD_EARLY_ASSET, true)];
    root_rows.extend((0..CROWD_INERT_ROWS).map(|index| {
        lsl_row(
            CROWD_INERT_ITEM + index as u128,
            CROWD_INERT_ASSET + index as u128,
            false,
        )
    }));
    Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![
                    placed_part(
                        CROWD_ROOT_UUID,
                        CROWD_AGENT,
                        CROWD_AT,
                        "CrowdRoot",
                        root_rows,
                    ),
                    placed_part(
                        CROWD_CHILD_UUID,
                        CROWD_AGENT,
                        CROWD_CHILD_AT,
                        "CrowdChild",
                        vec![lsl_row(CROWD_LATE_ITEM, CROWD_LATE_ASSET, true)],
                    ),
                ],
            }]),
            None,
        )
        .unwrap(),
    )
}

/// Seat the agent the three legs ride: attached with the region's own default
/// rights, then its login pose, which is what makes it an active presence for
/// `can_delete` and `can_take`. The answer is the viewer's feed, so the run can
/// read the packets the departure sent it.
fn seat(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    frame
        .attach(
            agent,
            ViewerLink {
                feed: Arc::clone(&feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    outfit: Default::default(),
                    first_name: "End".into(),
                    last_name: "Proof".into(),
                    title: String::new(),
                    visual_params: vec![1],
                    texture: vec![2],
                    height: 1.9,
                    hover: 0.0,
                }),
                teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                rights: DeleteRights::default(),
                god: GodController::default(),
            },
        )
        .expect("the frame takes the attach")
        .blocking_wait()
        .expect("the attach lands");
    frame
        .post_login(
            agent,
            Presence {
                position: AGENT_AT,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0, 0.0, 0.0],
                control_flags: 0,
                draw_distance: 255.0,
            },
            Uuid::nil(),
        )
        .expect("the frame takes the pose")
        .blocking_wait()
        .expect("the pose lands");
    feed
}

/// Start one object's speaker through the region-start path the production
/// region start runs, and hold the outcome so a refused start fails here and
/// not as a stall later.
fn start_speaker(
    frame: &TerrainFrame,
    sink: RegionSink,
    part: u128,
    item: u128,
    asset: u128,
    source: String,
    what: &str,
) {
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(item),
                part_id: Uuid::from_u128(part),
                asset_id: Uuid::from_u128(asset),
            },
            source.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap_or_else(|error| panic!("the frame refused {what}'s start: {error}"))
        .blocking_wait()
        .unwrap_or_else(|error| panic!("{what}'s start failed: {error}"));
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "{what} did not start: {outcome:?}"
    );
}

/// The admitted local id of the part with `uuid`, read back off the frame the
/// way the region's own rez wiring reads it: admission reassigns every part's
/// local id from the frame's counter, and a removed part is hidden and answers
/// `None`, which is what the two legs' premises read.
fn local_of(frame: &TerrainFrame, uuid: Uuid) -> u32 {
    frame
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("the frame admits {uuid}"))
}

/// Everything the sink handed over: the channel and the bytes of every say,
/// in order. A fault or a kill is a failure of the run itself — a refusal
/// stops the script and the run's marks never arrive — so it panics here with
/// the reason rather than stalling the wait.
#[derive(Default)]
struct Notes {
    says: Vec<(i32, Vec<u8>)>,
    /// The event completions, which the two speakers post none of: they are
    /// counted so an unexpected one is visible in a failure message and not
    /// mistaken for a say.
    ran: usize,
}

impl Notes {
    fn push(&mut self, note: RegionNote) {
        match note {
            RegionNote::Says(more) => self
                .says
                .extend(more.into_iter().map(|say| (say.channel, say.message))),
            RegionNote::Ran(more) => self.ran += more.len(),
            RegionNote::Fault(fault) => panic!("the session faulted: {fault}"),
            RegionNote::Killed { message } => panic!("the script was killed: {message}"),
        }
    }

    /// The channel-0 lines as text, in order.
    fn lines(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
            .collect()
    }

    fn count(&self, line: &str) -> usize {
        self.lines().iter().filter(|said| *said == line).count()
    }

    /// The shouts, on the pin's debug channel (`SlConst.cs` 77): a refusal, a
    /// throttle or a kill shout lands here, and this run expects none.
    fn shouts(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
            .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
            .collect()
    }
}

/// The lines a run counts, spelled into a wait's failure message so a stalled
/// flow says which object was silent and how far it got.
fn said(witness: &[(&str, usize)], notes: &Notes) -> String {
    witness
        .iter()
        .map(|(line, want)| format!("said {line} {} of the {want}", notes.count(line)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Collect until `want(notes)` or the bound, panicking with what arrived so a
/// stalled flow says where it stalled. `witness` names the lines the run counts
/// and how many of each it waited for.
fn collect_until(
    rx: &mpsc::Receiver<RegionNote>,
    notes: &mut Notes,
    want: impl Fn(&Notes) -> bool,
    bound: Duration,
    what: &str,
    witness: &[(&str, usize)],
) {
    let until = Instant::now() + bound;
    while !want(notes) {
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "{what}: {}, with {} ran entries",
            said(witness, notes),
            notes.ran,
        );
        match rx.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(note) => notes.push(note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the sink went away {what}: {}", notes.lines().len())
            }
        }
    }
}

/// Hold a window over the sink, draining it, and report how many of each line
/// arrived inside it.
fn hold_window(rx: &mpsc::Receiver<RegionNote>, notes: &mut Notes, window: Duration) {
    let until = Instant::now() + window;
    while Instant::now() < until {
        let left = until.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(note) => notes.push(note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the sink went away in the window: {}", notes.lines().len())
            }
        }
    }
}

/// Hold a window until the sink has been quiet for `settle`, then return: the
/// notes the thread already produced are in flight over the channel, and the
/// window that follows must not count one of them as a line said after the
/// end.
fn settle(rx: &mpsc::Receiver<RegionNote>, notes: &mut Notes, quiet: Duration) {
    // The cap keeps a run whose script never fell silent from spending the
    // whole quiet on a note that keeps arriving; that run fails on the
    // window's own count, not here.
    let cap = Instant::now() + quiet * 4;
    let mut until = Instant::now() + quiet;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(note) => {
                notes.push(note);
                until = Instant::now() + quiet;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if Instant::now() >= until || Instant::now() >= cap {
                    return;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The script thread's own record of one item's held session, read back
/// through the frame. `None` is the thread having released it.
fn held(frame: &TerrainFrame, item: Uuid, what: &str) -> Option<(String, usize)> {
    frame
        .script_session_state(item)
        .unwrap_or_else(|error| panic!("the frame did not answer the read-back {what}: {error}"))
}

/// Poll the thread's record of one item until it says whether the session is
/// held or gone, or the bound passes.
fn wait_held(
    frame: &TerrainFrame,
    item: Uuid,
    want: bool,
    bound: Duration,
    what: &str,
) -> Option<(String, usize)> {
    let until = Instant::now() + bound;
    loop {
        let state = held(frame, item, what);
        if state.is_some() == want {
            return state;
        }
        assert!(
            Instant::now() < until,
            "the bound passed waiting for the script thread's record of {what}: {} (wanted {})",
            state
                .map(|(name, queue)| format!("{name}, queue {queue}"))
                .unwrap_or_else(|| "gone".to_owned()),
            if want { "held" } else { "gone" }
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Poll the thread's record of one item until the session is gone, or the
/// bound passes. The sink is drained while the run waits, so a failure carries
/// what the object said on the way too: an end that never landed leaves the
/// object still speaking, and those lines are the witness the bound alone is
/// not. A bound that passes is a failure of the run, not a wait to be resumed.
///
/// This answers nothing, and a caller that wants the state does not take a read
/// afterwards: its only exit short of the panic is the poll that found the
/// session gone, so a read taken after it answers `None` by construction, and a
/// caller that carried that off would be recording a constant as a read of the
/// run and asserting on a statement that cannot fail. The bound and the witness
/// in the panic are the whole answer this function gives. A caller that wants the
/// transition takes its read of the held side before the departure, where the
/// state can still differ, and this function's own exit is the far side.
fn wait_end(
    frame: &TerrainFrame,
    rx: &mpsc::Receiver<RegionNote>,
    notes: &mut Notes,
    item: Uuid,
    bound: Duration,
    what: &str,
    witness: &[(&str, usize)],
) {
    let until = Instant::now() + bound;
    loop {
        let state = held(frame, item, what);
        if state.is_none() {
            return;
        }
        while let Ok(note) = rx.try_recv() {
            notes.push(note);
        }
        if Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        panic!(
            "{what}: the bound passed and the script thread still holds the session ({:?}). \
             While the run waited it {} — an end that never landed leaves the object speaking",
            state,
            said(witness, notes),
        );
    }
}

/// What the viewer was sent on the way out, as two lists off **one** take.
///
/// A refused copy answers with `No permission to take copy object <name>`
/// (`Scene.cs` 2997-3013), and a refusal leaves the prim in the scene exactly as
/// an admitted one does — so without the alerts the take copy leg would pass on a
/// refusal, and the leg would prove nothing about the end of an object's scripts.
/// A removed object answers with `SendKillObject`, which is the pin's
/// `kills-sent` read from the other side (`AsyncSceneObjectGroupDeleter.cs`
/// 131-135 gates `DeleteSceneObject` on `permissionToDelete`, and a take copy
/// passes false). Both readings have to come off one `take_avatar_packets`, which
/// drains the feed, so a second call would answer empty and hide whichever of the
/// two it did not make first.
fn viewer_sent(feed: &ViewerFeed) -> (Vec<String>, Vec<u32>) {
    let mut alerts = Vec::new();
    let mut kills = Vec::new();
    for packet in feed.take_avatar_packets(usize::MAX) {
        match packet {
            AvatarPacket::Alert(text) if text.contains("take copy") => alerts.push(text),
            AvatarPacket::Kill(ids) => kills.extend(ids),
            _ => {}
        }
    }
    (alerts, kills)
}

/// The derez jobs the frame admitted and queued, drained off the take inbox —
/// the channel the region's copy worker takes, which
/// [`TerrainFrame::take_inbox`] hands over once and the frame holds its receiver
/// until then (`crates/ferroan-scene/src/frame/scene_open.rs`).
///
/// A test frame has no copy worker, and that is not a closed channel: the
/// receiver is the frame's own, so an admitted job lands in the buffer and stays
/// there. `enqueue_derez_copies`' `Closed` arm is the missing worker, and it
/// answers with a log line and not with a refusal the viewer sees. Taking the
/// inbox once and draining it after the departure is therefore this run's
/// reading of what the frame did admit. Every job the drain takes back frees its
/// `region.take-jobs` slot, which is the frame's reservation and not a figure
/// this run reports.
fn take_jobs(frame: &TerrainFrame) -> Vec<TakeJob> {
    let mut inbox = frame.take_inbox().expect("the frame has a take inbox");
    let mut jobs = Vec::new();
    loop {
        match inbox.try_recv() {
            Ok(job) => jobs.push(job),
            Err(TryRecvError::Empty) => break,
            // Not reachable on a frame whose receiver this run holds, and not
            // read as an empty channel if it ever is: an empty channel here
            // would say the departure was never admitted, which is the opposite
            // of what a closed one would mean.
            Err(TryRecvError::Disconnected) => {
                panic!(
                    "the frame's take channel closed with {} job(s) taken",
                    jobs.len()
                )
            }
        }
    }
    jobs
}

/// Every group's root uuid, in admitted order. An admitted group always carries
/// its root part, which [`TakeJob::groups`]' own doc states, and a group that
/// did not answers nil here and fails the comparison below rather than panicking
/// inside the read.
fn root_uuids(groups: &[ObjectGroup]) -> Vec<Uuid> {
    groups
        .iter()
        .map(|group| match group.parts.first() {
            Some(part) => part.uuid,
            None => Uuid::nil(),
        })
        .collect()
}

/// What the leg's departure was admitted as: the action the take channel carries
/// and the root uuid of every group its job holds.
///
/// The plain delete with the trash setting off removes the group without a copy
/// and so rides no job at all — the pin's `DeleteSceneObject(g, false)` at
/// `Scene.Inventory.cs` 3027-3030 (Pin10 `7dbaf74dd6`), which Ferroan's
/// `derez_objects` reaches through its `plain` list and not through
/// `enqueue_derez_copies`. A take and a take copy each ride one job for the
/// subject and differ in nothing but the action, which is also the whole of the
/// difference on the pin's side: the copy is written by the worker, and
/// `DeleteGroupFromScene` runs for one and not the other
/// (`AsyncSceneObjectGroupDeleter.cs` 84-88 and 131-135).
fn admitted_as(leg: Leg) -> Vec<(DerezAction, Vec<Uuid>)> {
    let subject = Uuid::from_u128(SUBJECT_UUID);
    match leg {
        Leg::Delete => Vec::new(),
        Leg::Take => vec![(DerezAction::Take, vec![subject])],
        Leg::TakeCopy => vec![(DerezAction::TakeCopy, vec![subject])],
    }
}

/// What one leg's run observed, read back by the recording comparison and ignored
/// by the three legs' own tests, which assert as they go.
///
/// Every field is accurate for all three legs and not only for the take copy: a
/// deleted or taken object leaves the scene and loses its session and says nothing
/// across the window, which is what the fields hold for those legs. Only
/// `a_taken_copy_is_read_against_the_pins_recording` reads them, and only for
/// `Leg::TakeCopy`.
struct Observations {
    /// The subject's group is still live in the scene, by local id — the pin's
    /// `group-in-scene`.
    group_in_scene: bool,
    /// The script thread still holds the subject's session. This is Ferroan's
    /// reading of the pin's `unloads-posted 0` and `row-after-copy false`: the
    /// session an unload would have retired, and Ferroan keeps no other record of
    /// an end than the one this holds. The take copy leg carries it off a read of
    /// the thread's record; the two ending legs carry it off [`wait_end`]'s exit
    /// condition, which is that same read and answers `None` by the time an arm
    /// could take another.
    session_held: bool,
    /// The subject's own lines across the window held after the departure — the
    /// pin's `said-after-copy`, which for Ferroan's timer script is a count and
    /// not the list of lines the pin's two-sleep script says.
    said_after: usize,
    /// The kills the viewer was sent — the pin's `kills-sent`.
    kills: Vec<u32>,
    /// The take-copy refusals the viewer was sent — the pin's
    /// `permissions-module false`, whose Ferroan counterpart is a copy that was
    /// admitted and not denied.
    alerts: Vec<String>,
    /// What the departure was admitted as, read off the frame's take inbox by
    /// [`take_jobs`]: each job's action and the root uuid of every group it
    /// holds. This is the positive half of `alerts`' counterpart, and the two
    /// are not the same reading. An empty alert list is what a refusal not having
    /// happened looks like, and it is also what a departure the frame never
    /// admitted looks like, so on its own it cannot say the copy was admitted;
    /// the job on the channel says which action and for which object. The three
    /// legs answer three different things here, which is [`admitted_as`].
    copy_jobs: Vec<(DerezAction, Vec<Uuid>)>,
}

/// The departure the leg raises, through the frame's inbound queue.
fn depart(frame: &TerrainFrame, agent: Uuid, local: u32, leg: Leg) {
    match leg {
        Leg::Delete => {
            // The plain delete: the trash setting off, as the no-trash path
            // needs, and as the pin's own `DeleteToInventory` branch decides.
            frame
                .set_use_trash_on_delete(false)
                .expect("the frame takes the setting")
                .blocking_wait()
                .expect("the setting lands");
            frame
                .derez_delete(agent, Uuid::nil(), vec![local])
                .expect("the frame takes the delete");
        }
        Leg::Take => {
            frame
                .derez_take(agent, false, Uuid::nil(), vec![local])
                .expect("the frame takes the take");
        }
        Leg::TakeCopy => {
            frame
                .derez_take(agent, true, Uuid::nil(), vec![local])
                .expect("the frame takes the take copy");
        }
    }
    // The frame runs the inbound message on its own thread; one flush puts it
    // behind the departure.
    frame
        .frames()
        .expect("the frame answers the flush")
        .blocking_wait()
        .expect("the flush lands");
}

/// One leg's whole run, and what it observed.
fn run(leg: Leg) -> Observations {
    // The region's services reach a runtime weakly; the frame's own threads do
    // not, but the read-back and the take channel are tokio's, so the run holds
    // one for its length and calls the blocking reads off its workers.
    let _runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the runtime builds");
    let frame = two_speaker_frame();
    let agent = Uuid::from_u128(AGENT);
    let feed = seat(&frame, agent);

    // One channel for both speakers: `RegionSink` is a box and not clonable,
    // so each start takes its own box over a clone of the sender.
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let subject_sink: RegionSink = {
        let tx = tx.clone();
        Box::new(move |note| {
            let _ = tx.send(note);
        })
    };
    let neighbour_sink: RegionSink = {
        let tx = tx.clone();
        Box::new(move |note| {
            let _ = tx.send(note);
        })
    };
    let subject = Uuid::from_u128(SUBJECT_ITEM);
    let neighbour = Uuid::from_u128(NEIGHBOUR_ITEM);
    start_speaker(
        &frame,
        subject_sink,
        SUBJECT_UUID,
        SUBJECT_ITEM,
        SUBJECT_ASSET,
        speaker(SUBJECT_LINE),
        "the subject",
    );
    start_speaker(
        &frame,
        neighbour_sink,
        NEIGHBOUR_UUID,
        NEIGHBOUR_ITEM,
        NEIGHBOUR_ASSET,
        speaker(NEIGHBOUR_LINE),
        "the neighbour",
    );

    let mut notes = Notes::default();
    let witness = [(SUBJECT_LINE, TICKS_BEFORE), (NEIGHBOUR_LINE, TICKS_BEFORE)];
    // Phase one: both objects are speaking on their own timers, and the thread
    // holds both sessions. This is the run's "where it was".
    collect_until(
        &rx,
        &mut notes,
        |notes| {
            notes.count(SUBJECT_LINE) >= TICKS_BEFORE && notes.count(NEIGHBOUR_LINE) >= TICKS_BEFORE
        },
        START_BOUND,
        "the two speakers never started",
        &witness,
    );
    let subject_before = wait_held(&frame, subject, true, END_BOUND, "the subject's start");
    let neighbour_before = wait_held(&frame, neighbour, true, END_BOUND, "the neighbour's start");
    assert!(
        subject_before.is_some() && neighbour_before.is_some(),
        "the thread holds a session for neither object before the departure"
    );
    assert!(
        notes.shouts().is_empty(),
        "the run shouted before the departure: {:?}",
        notes.shouts()
    );

    let local = local_of(&frame, Uuid::from_u128(SUBJECT_UUID));
    depart(&frame, agent, local, leg);

    // The departure's own admission, read off the channel the region's copy
    // worker takes, and read here rather than at the far end of the run because
    // it is the premise the rest of the run rests on. The alert list read at
    // that far end is silent on a departure the frame never admitted, so without
    // this the take copy leg would pass on a run whose derez did nothing at all:
    // the prim stays, the session stays, the line goes on and the feed carries no
    // refusal, which is every observation the leg and the pin's comparison both
    // make.
    let copy_jobs: Vec<(DerezAction, Vec<Uuid>)> = take_jobs(&frame)
        .iter()
        .map(|job| (job.action, root_uuids(&job.groups)))
        .collect();
    assert_eq!(
        copy_jobs,
        admitted_as(leg),
        "{}: the frame's take channel held something other than the departure this leg raises",
        leg.name()
    );

    let observed = match leg {
        Leg::TakeCopy => {
            // The prim stays, so the script stays: the object goes on saying
            // its line across the window and the thread still holds it.
            let alpha = notes.count(SUBJECT_LINE);
            let omega = notes.count(NEIGHBOUR_LINE);
            hold_window(&rx, &mut notes, SILENCE_WINDOW);
            assert!(
                notes.count(SUBJECT_LINE) >= alpha + TICKS_BEFORE,
                "{} stopped speaking across the take copy's window: alpha {alpha}, now {}",
                leg.name(),
                notes.count(SUBJECT_LINE)
            );
            assert!(
                notes.count(NEIGHBOUR_LINE) >= omega + TICKS_BEFORE,
                "the neighbour stopped speaking across the window: omega {omega}, now {}",
                notes.count(NEIGHBOUR_LINE)
            );
            let group_id = frame.local_id_of_uuid(Uuid::from_u128(SUBJECT_UUID));
            assert_eq!(
                group_id,
                Some(local),
                "the take copy removed the subject's group; the pin's `TakeCopy` leaves the prim in the scene"
            );
            let subject_session = held(&frame, subject, "the subject after the take copy");
            assert!(
                subject_session.is_some(),
                "the take copy released the subject's session; the pin's `TakeCopy` leaves the prim and its scripts in the scene"
            );
            assert!(
                held(&frame, neighbour, "the neighbour after the take copy").is_some(),
                "the take copy released the neighbour's session"
            );
            // The two booleans are carried off the reads above and not written as
            // literals: an assertion panics on its way here when the value it
            // states is false, but the recording comparison below reads this
            // struct's fields, and a literal there would check the fixture against
            // constants the run produced nothing. `said_after` is the delta off the
            // notes.
            let (alerts, kills) = viewer_sent(&feed);
            Observations {
                group_in_scene: group_id.is_some(),
                session_held: subject_session.is_some(),
                // Read as a count and not as the pin's list: Ferroan's speaker
                // says one line every tick and the pin's script says two different
                // lines inside one run, so the count is what both sides can carry.
                said_after: notes.count(SUBJECT_LINE) - alpha,
                kills,
                alerts,
                copy_jobs,
            }
        }
        Leg::Delete | Leg::Take => {
            // The thread's own record drops the item first: the end rode the
            // store's queue into the frame's drain and then into the thread's
            // command queue, and the session is gone.
            wait_end(
                &frame,
                &rx,
                &mut notes,
                subject,
                END_BOUND,
                &format!("{}'s end", leg.name()),
                &witness,
            );
            // The premise, read after the end landed: the group left the
            // scene, as `DeleteGroupFromScene` removes it, and a removed part
            // is hidden. The end is recorded inside the removal, so by now the
            // part has gone.
            let group_id = frame.local_id_of_uuid(Uuid::from_u128(SUBJECT_UUID));
            assert_eq!(
                group_id,
                None,
                "{} left the subject's part live in the scene",
                leg.name()
            );
            // The in-flight notes land now, and the window below counts from
            // after them.
            settle(&rx, &mut notes, SETTLE);
            let alpha = notes.count(SUBJECT_LINE);
            let omega = notes.count(NEIGHBOUR_LINE);
            hold_window(&rx, &mut notes, SILENCE_WINDOW);
            assert_eq!(
                notes.count(SUBJECT_LINE),
                alpha,
                "{} kept speaking after its end: alpha {alpha}, now {} — {:?}",
                leg.name(),
                notes.count(SUBJECT_LINE),
                notes.lines()
            );
            assert!(
                notes.count(NEIGHBOUR_LINE) >= omega + TICKS_BEFORE,
                "the neighbour stopped speaking while {} was gone: omega {omega}, now {}",
                leg.name(),
                notes.count(NEIGHBOUR_LINE)
            );
            assert!(
                held(&frame, neighbour, "the neighbour while the subject is gone").is_some(),
                "the departure released the neighbour's session too"
            );
            // The subject's own session is not read again here, and the take copy
            // leg's read above is not taken here either. `wait_end`'s only exit
            // short of its panic is the poll in which the thread's record answered
            // `None`, so any read taken after it answers `None` by construction: an
            // assertion on that read is a statement that cannot fail, and carrying
            // the value into `session_held` records a constant as a read of the
            // run. Reading before the wait instead and asserting `Some` would be
            // worse than redundant, because the frame runs the inbound message on
            // its own thread and [`depart`] ends in a blocking flush, so the end
            // can already have landed by the time this arm starts and the
            // assertion would be a flake rather than a witness. The transition's
            // two witnesses are the read before the departure, which asserts the
            // session is held, and [`wait_end`] itself, which panics with the run's
            // state when the bound passes and an end never landed.
            //
            // `group_in_scene` is still the lookup the equality assert just made,
            // and `said_after` the delta that assert pinned to nothing.
            // `session_held` is the `false` those two witnesses establish, written
            // as a literal and not carried off a read: this struct's fields are
            // read only by `a_taken_copy_is_read_against_the_pins_recording`,
            // which drives `Leg::TakeCopy` and carries that leg's value off that
            // leg's own read, and the two ending legs discard what `run` answers.
            let (alerts, kills) = viewer_sent(&feed);
            Observations {
                group_in_scene: group_id.is_some(),
                session_held: false,
                said_after: notes.count(SUBJECT_LINE) - alpha,
                kills,
                alerts,
                copy_jobs,
            }
        }
    };
    // Neither object was refused, throttled or killed on the way: the silence
    // of a departed object is the end of its scripts and not a shout, and the
    // take copy leg's prim stayed because the copy was admitted and not
    // refused.
    assert!(
        notes.shouts().is_empty(),
        "{}: the run shouted — {:?}",
        leg.name(),
        notes.shouts()
    );
    // The take was admitted and not refused, read off the list the arm took off
    // the feed: `take_avatar_packets` drains, so the arm's take is the only one.
    assert!(
        observed.alerts.is_empty(),
        "{}: the take was refused — {:?}",
        leg.name(),
        observed.alerts
    );
    observed
}

/// A deleted object falls silent, and the thread's own count of its scripts
/// comes back.
#[test]
fn a_deleted_object_stops_speaking() {
    run(Leg::Delete);
}

/// A taken object falls silent, and the thread's own count of its scripts
/// comes back.
#[test]
fn a_taken_object_stops_speaking() {
    run(Leg::Take);
}

/// A take copy ends nothing: the object goes on speaking.
#[test]
fn a_taken_copy_keeps_speaking() {
    run(Leg::TakeCopy);
}

/// A linkset holding more script rows than `MAX_PENDING_SCRIPT_ENDS` ends every
/// one of its scripts, the row past the figure included.
///
/// The premise is the walk's order: the group's parts answer root first and
/// the rows of each part in order, so the child's row is the last in the batch
/// and sits past `MAX_PENDING_SCRIPT_ENDS` (64) while the early speaker's is
/// the first. The two straddle the figure on purpose. A record side that
/// truncated a departure's batch at it — which is what 64 used to do — ends the
/// early one and leaves the late one held by the thread and still saying its
/// line, on a script thread that is taking every command, because the
/// truncation needs no wedged thread and only a big enough group.
///
/// The seventy-odd rows the region never starts are not decoration: the pin
/// posts an end for every LSL row of every part, not only for the ones it has a
/// session for (`RemoveScriptInstances` walks `m_scripts`, which
/// `gatherScriptsAndQueryStates` fills from every `InvType == LSL` item), and
/// the thread drops the uuids it does not hold. So the batch is the group's row
/// count, and a cap sized against the sessions would have been sized against the
/// wrong number.
#[test]
fn a_linkset_holding_more_script_rows_than_the_bound_ends_every_session() {
    let _runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the runtime builds");
    let frame = crowd_frame();
    let agent = Uuid::from_u128(CROWD_AGENT);
    seat(&frame, agent);

    let (tx, rx) = mpsc::channel::<RegionNote>();
    let early_sink: RegionSink = {
        let tx = tx.clone();
        Box::new(move |note| {
            let _ = tx.send(note);
        })
    };
    let late_sink: RegionSink = {
        let tx = tx.clone();
        Box::new(move |note| {
            let _ = tx.send(note);
        })
    };
    start_speaker(
        &frame,
        early_sink,
        CROWD_ROOT_UUID,
        CROWD_EARLY_ITEM,
        CROWD_EARLY_ASSET,
        speaker(CROWD_EARLY_LINE),
        "the crowd's early speaker",
    );
    start_speaker(
        &frame,
        late_sink,
        CROWD_CHILD_UUID,
        CROWD_LATE_ITEM,
        CROWD_LATE_ASSET,
        speaker(CROWD_LATE_LINE),
        "the crowd's late speaker",
    );

    let mut notes = Notes::default();
    let witness = [
        (CROWD_EARLY_LINE, TICKS_BEFORE),
        (CROWD_LATE_LINE, TICKS_BEFORE),
    ];
    collect_until(
        &rx,
        &mut notes,
        |notes| {
            notes.count(CROWD_EARLY_LINE) >= TICKS_BEFORE
                && notes.count(CROWD_LATE_LINE) >= TICKS_BEFORE
        },
        START_BOUND,
        "the crowd's two speakers never started",
        &witness,
    );
    let early = Uuid::from_u128(CROWD_EARLY_ITEM);
    let late = Uuid::from_u128(CROWD_LATE_ITEM);
    assert!(
        wait_held(&frame, early, true, END_BOUND, "the early speaker's start").is_some(),
        "the thread holds no session for the row past the bound's other end"
    );
    assert!(
        wait_held(&frame, late, true, END_BOUND, "the late speaker's start").is_some(),
        "the thread holds no session for the child's row, which is the one past the bound"
    );
    assert!(
        notes.shouts().is_empty(),
        "the run shouted before the departure: {:?}",
        notes.shouts()
    );

    let local = local_of(&frame, Uuid::from_u128(CROWD_ROOT_UUID));
    depart(&frame, agent, local, Leg::Delete);

    // The late speaker first: it is the row a cap would have dropped, and
    // waiting on it is what reddens when the record side truncates.
    wait_end(
        &frame,
        &rx,
        &mut notes,
        late,
        END_BOUND,
        "the linkset's end, the late speaker",
        &witness,
    );
    wait_end(
        &frame,
        &rx,
        &mut notes,
        early,
        END_BOUND,
        "the linkset's end, the early speaker",
        &witness,
    );
    assert_eq!(
        frame.local_id_of_uuid(Uuid::from_u128(CROWD_ROOT_UUID)),
        None,
        "the linkset left the scene"
    );
    settle(&rx, &mut notes, SETTLE);
    let kappa = notes.count(CROWD_EARLY_LINE);
    let lambda = notes.count(CROWD_LATE_LINE);
    hold_window(&rx, &mut notes, SILENCE_WINDOW);
    assert_eq!(
        notes.count(CROWD_EARLY_LINE),
        kappa,
        "the early speaker kept speaking after its end: {kappa}, now {}",
        notes.count(CROWD_EARLY_LINE)
    );
    assert_eq!(
        notes.count(CROWD_LATE_LINE),
        lambda,
        "the late speaker kept speaking after its end: {lambda}, now {} — the end of a row \
         past the bound never reached the script thread",
        notes.count(CROWD_LATE_LINE)
    );
    assert!(
        notes.shouts().is_empty(),
        "the run shouted — {:?}",
        notes.shouts()
    );
}

// ---------------------------------------------------------------------------
// The pin's own recording of a take copy
// ---------------------------------------------------------------------------

/// The pin the recording was written at: the one `REFERENCES.md` names for
/// everything but the Jolt oracles (D157). `tools/script-oracle` writes it into the
/// fixture's first line and the digest file beside it carries the script's sha256,
/// which `crates/ferroan-scripting/tests/script_oracle_digests.rs` refuses a
/// fixture whose bytes have moved; the line below is the check that the bytes this
/// run reads are the bytes the pinned checkout wrote and not one an older pin left
/// behind.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The section of the recording this comparison reads.
const TAKEN_COPY_SECTION: &str = "take-copy-keeps-script";

/// One section of the recording: its name and the facts under it, in the order the
/// set wrote them.
struct Section {
    name: String,
    facts: Vec<(String, String)>,
}

impl Section {
    /// One fact's value. A section that lost a fact this comparison reads panics
    /// here rather than answering `None` into an assertion that would then pass on
    /// the absence, the way
    /// `crates/ferroan-scene/src/frame/tests/script_end_store_arms.rs` does.
    fn fact(&self, key: &str) -> &str {
        self.facts
            .iter()
            .find(|(name, _)| name == key)
            .unwrap_or_else(|| panic!("section `{}` states no `{key}`", self.name))
            .1
            .as_str()
    }

    /// The keys the section states, in the order it states them.
    fn keys(&self) -> Vec<&str> {
        self.facts.iter().map(|(key, _)| key.as_str()).collect()
    }
}

/// The recording's pin and its sections. The head lines are space-separated and
/// the facts under a section are tab-separated, the form every set writes; a line
/// in neither form is a fact this parser does not know and stops the run, so a
/// recording that grows a shape this comparison ignores fails here instead of
/// quietly comparing against half of it.
fn recording() -> (String, Vec<Section>) {
    let text = include_str!("../../../fixtures/script-oracle/script-state-at-stop.txt");
    let mut pin = String::new();
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("pin ") {
            assert!(pin.is_empty(), "the recording names its pin twice");
            pin = rest.to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("section ") {
            sections.push(Section {
                name: rest.to_string(),
                facts: Vec::new(),
            });
            continue;
        }
        // The script asset's sha256, which the digest file beside the fixture
        // carries. This comparison reads no fact off the script itself — the pin's
        // two-sleep script and this run's timer speaker are not the same script and
        // are not meant to be — so the line is passed over rather than folded into
        // a section it belongs to.
        if line.starts_with("script ") {
            continue;
        }
        let (key, value) = line.split_once('\t').unwrap_or_else(|| {
            panic!("the recording states `{line}`, which is neither a head nor a fact")
        });
        sections
            .last_mut()
            .unwrap_or_else(|| panic!("the recording states `{key}` before any section"))
            .facts
            .push((key.to_string(), value.to_string()));
    }
    (pin, sections)
}

/// One named section, or a panic naming what the recording does hold.
fn section<'a>(sections: &'a [Section], name: &str) -> &'a Section {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| {
            let held: Vec<&str> = sections
                .iter()
                .map(|section| section.name.as_str())
                .collect();
            panic!("the recording has no `{name}` section; it holds {held:?}")
        })
}

/// What this run does with one fact the pin's section states.
enum Account {
    /// The run reads the fact with the instrument the pin reads it with and both
    /// answer the same value, which the comparison asserts against the run below.
    Compared,
    /// The pin states the fact from an instrument Ferroan does not have and the run
    /// reads its counterpart instead, which the comparison asserts against below.
    /// The string names the counterpart, so the census reads as the comparison's
    /// own account of the section and not as a list of keys.
    Counterpart(&'static str),
    /// The run cannot read the fact. The string says why, and the reason is part of
    /// the comparison: a fact named here is one this run has looked at and cannot
    /// answer, and not one it has skipped.
    Unreadable(&'static str),
}

/// A take copy ends nothing, read against the pin's own recording of one.
///
/// `take-copy-keeps-script` is the leg `Leg::TakeCopy` had no recording of. The set
/// sends the derez through `Scene.DeRezObjects` into
/// `m_asyncSceneObjectDeleter.DeleteToInventory` with `permissionToDelete` false
/// (`Scene.Inventory.cs` 3022-3026 at Pin10 `7dbaf74dd6`), so the
/// `if (x.permissionToDelete)` guard (`AsyncSceneObjectGroupDeleter.cs` 131-135)
/// skips `DeleteSceneObject`, no unload is posted and neither of the pin's two
/// `DoUnload` arms is reached — which is why the two sections
/// `crates/ferroan-scene/src/frame/tests/script_end_store_arms.rs` compares are the
/// save arm's and not this one's. The copy does reach the engine read-only, and the
/// section records what the original script does *after* it: the rest of its two
/// says, beside the four things a take copy has to leave alone.
///
/// The two scripts are not the same script and are not meant to be. The pin's says
/// two different lines around a one-second sleep, so it has a run state to name at
/// the copy and a list to name after it; this run's speaker sets a 250 ms timer and
/// says one line every period, so it has neither, and the four facts that follow
/// from that are named `Unreadable` below rather than compared across a difference
/// that is the script's and not the implementation's. What the two do share is the
/// question: does an object whose script is running lose anything when a viewer
/// takes a copy of it.
#[test]
fn a_taken_copy_is_read_against_the_pins_recording() {
    let (pin, sections) = recording();
    assert_eq!(
        pin, PIN10,
        "the recording was not written at the pin this file cites"
    );
    let taken = section(&sections, TAKEN_COPY_SECTION);

    // The run, whole: the same `Leg::TakeCopy` the leg's own test drives, and the
    // observations it hands back.
    let observed = run(Leg::TakeCopy);

    // Two facts on the same instrument the pin reads them with.
    assert_eq!(taken.fact("group-in-scene"), "true", "the recording moved");
    assert!(
        observed.group_in_scene,
        "the pin's take copy leaves the group in the scene and this run's removed it"
    );
    assert_eq!(taken.fact("kills-sent"), "0", "the recording moved");
    assert!(
        observed.kills.is_empty(),
        "the pin's take copy kills nothing and this run's sent {} kill(s)",
        observed.kills.len()
    );

    // Four on the counterpart Ferroan has where the pin has another instrument.
    // No unload posted and no row left are one read here, because Ferroan keeps no
    // record of an end but the session an unload would have retired: the copy
    // raised no end, so the session stands, and there is no row for it to leave.
    assert_eq!(taken.fact("unloads-posted"), "0", "the recording moved");
    assert_eq!(taken.fact("row-after-copy"), "false", "the recording moved");
    assert!(
        observed.session_held,
        "the pin's take copy posts no unload and leaves no row, and this run's released the \
         subject's session"
    );
    // The pin states the admission as the absence of a permissions module — its rig
    // registers none, so `ScenePermissions.CanTakeCopyObject` takes its
    // null-handler arm (`Scene.Permissions.cs` 403-420) — and the run states it as
    // the absence of a refusal on the feed beside a job on the take channel. Both
    // are "the copy was admitted"; the divergence is the pin's own rig and the
    // section records it as `permissions-module false` rather than leaving it to
    // guess.
    assert_eq!(
        taken.fact("permissions-module"),
        "false",
        "the recording moved"
    );
    assert!(
        observed.alerts.is_empty(),
        "the pin's copy was admitted and this run's was refused: {:?}",
        observed.alerts
    );
    // The admission read positively, and not only as the absence of a refusal.
    // An empty alert list is what a copy that was admitted looks like, and it is
    // also what a departure the frame never admitted looks like: the prim stays
    // in the scene either way, the session stays either way, the script says its
    // line either way, and the feed carries no alert either way. The job on the
    // take channel is the one reading that separates them, because it is the
    // frame's own record of having admitted an action for an object — and the
    // pin's counterpart is the same step taken one stage further, `CopyToInventory`
    // writing the copy this run's frame has no inventory service to write
    // (`copies-added` below). A derez call removed from `depart`, or one that
    // routed the copy as a take, leaves every reading above green and reddens
    // this one, which is what it is here for.
    assert_eq!(
        observed.copy_jobs,
        vec![(DerezAction::TakeCopy, vec![Uuid::from_u128(SUBJECT_UUID)])],
        "the pin's take copy was admitted as one copy of the subject, and this run's take \
         channel held something else"
    );
    // The original goes on after the copy. The pin says two lines and this run
    // counts periods, so the comparison is that the script said more after the
    // copy than it had said before it, across a window six periods long.
    assert_eq!(
        taken.fact("said-after-copy"),
        "n=2,done",
        "the recording moved"
    );
    assert!(
        observed.said_after >= TICKS_BEFORE,
        "the pin's script finished its run after the take copy and this run's said {} line(s) \
         across the window",
        observed.said_after
    );

    // The census. Every fact the section states is either compared above or named
    // here with its reason, and the two lists have to be the section's whole: a
    // fact the set grows reddens this run instead of being read past, and a fact
    // named here and not stated reddens it too, so the account cannot drift away
    // from the recording in either direction. Sorted rather than ordered, because
    // the order the set writes its facts in is the set's own and not a claim this
    // comparison makes.
    let accounted: Vec<(&str, Account)> = vec![
        (
            "permissions-module",
            Account::Counterpart(
                "the copy was admitted, read as a take-copy job for the subject on the frame's \
                 take channel beside the absence of a refusal on the feed",
            ),
        ),
        (
            "runstate-at-copy",
            Account::Unreadable(
                "the pin's script is in a one-second sleep at the copy; this run's speaker sets \
                 a timer and is never in a sleep when the derez lands, and the frame answers a \
                 session's name and queue depth and not a Phlox run state",
            ),
        ),
        (
            "said-at-copy",
            Account::Unreadable(
                "the pin's script says `start` and `n=1` around that sleep, so there is a list \
                 before the copy; this run's speaker says one line every period and the run \
                 counts lines rather than naming them",
            ),
        ),
        ("group-in-scene", Account::Compared),
        (
            "group-deleted",
            Account::Unreadable(
                "`ObjectGroup` carries no deleted flag, so the frame's map from uuid to local id \
                 is the whole of what it has and `group-in-scene` is that reading; the pin reads \
                 `SceneObjectGroup.IsDeleted` beside it (`EntityBase.cs` 90)",
            ),
        ),
        (
            "item-in-its-prim",
            Account::Unreadable(
                "the run reads the group and the session and not the prim's inventory, so the row \
                 staying in its prim is witnessed indirectly — the session stands, and the two \
                 legs above show what happens to it when the prim goes",
            ),
        ),
        ("kills-sent", Account::Compared),
        (
            "copies-added",
            Account::Unreadable(
                "the run's frame carries no inventory service, so there is nowhere for a copy to \
                 land and the leg reads the admission and not the payload; the pin's copy is \
                 written by `BasicInventoryAccessModule`",
            ),
        ),
        (
            "unloads-posted",
            Account::Counterpart("the session still stands, which is the record Ferroan has"),
        ),
        (
            "row-after-copy",
            Account::Counterpart("the same session read: Ferroan writes no row for a take copy"),
        ),
        (
            "said-after-copy",
            Account::Counterpart("the subject's own lines across the window, counted"),
        ),
        (
            "runstate-after",
            Account::Unreadable(
                "`Waiting` is the Phlox run state a finished script is left in; the frame answers \
                 a session's name and queue depth and not that state, and this run's speaker has \
                 no run left to finish",
            ),
        ),
    ];
    for (key, account) in &accounted {
        match account {
            Account::Compared => {}
            Account::Counterpart(note) | Account::Unreadable(note) => assert!(
                !note.is_empty(),
                "`{key}` is accounted for with no reason, and a fact the run cannot read has to \
                 say why it cannot"
            ),
        }
    }
    let mut stated = taken.keys();
    stated.sort_unstable();
    let mut named: Vec<&str> = accounted.iter().map(|(key, _)| *key).collect();
    named.sort_unstable();
    assert_eq!(
        stated, named,
        "the recording's `{TAKEN_COPY_SECTION}` section and this comparison's account of it \
         disagree on what it states"
    );
}
