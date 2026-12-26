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
//!   guard on Ferroan's side, `DeleteGroupFromScene` on the pin's).
//! - with the record call dropped from `remove_group`, the first two legs'
//!   sessions never drop and the run fails on the bound; the window behind
//!   that bound would carry the object's line still, which is the say witness
//!   the bound stands in for.
//!
//! Nothing here calls the inner function. The departure rides the frame's
//! inbound queue and the end rides the store's queue into the frame's own
//! drain, which is the production path from the viewer's message to the last
//! event the script thread runs.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_ALL_EFFECTIVE};
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup,
    ObjectPart, Presence, RegionNote, RegionScriptItem, RegionScriptOutcome, RegionSink,
    TerrainFrame, ViewerLink, blank_part,
};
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

/// The placed prim a speaker rezzes into, as the region's own tests build
/// theirs: the owner, the default shape, no scale, the run's name and UUID,
/// at the run's position with an identity rotation and no velocity, and one
/// running LSL item.
///
/// The masks are the copyable object's, not `blank_part`'s zeros: the owner's
/// and the base masks carry the effective bits and the item's own permissions
/// carry them too, because `LinksetPermissions::from_parts` intersects every
/// non-landmark inventory row's `current_permissions` into the owner's mask
/// (`client_flags.rs` 118-155). With zeros the owner's effective mask has no
/// `PERM_COPY`, `can_copy` refuses, and a take copy is denied by
/// `ActionPermissions::allows` (`object_permissions.rs` 261) — which leaves the
/// prim in the scene exactly as an admitted one does, so the leg would pass on
/// a refusal. `Take` and `Delete` answer `own` before the mask is read, so
/// only the copy leg needs them.
fn scripted_part(uuid: u128, item: u128, asset: u128, at: [f32; 3], name: &str) -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = Uuid::from_u128(PRIM_OWNER);
    part.name = name.to_owned();
    part.group_position = at;
    part.velocity = [0.0; 3];
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.owner_mask = PERM_ALL_AND_EXPORT;
    part.base_mask = PERM_ALL_AND_EXPORT;
    part.next_owner_mask = PERM_ALL_EFFECTIVE;
    part.items.push(InventoryItem {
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
        running: true,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
    });
    part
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

/// Seat the agent the three legs ride: attached with the region's own default
/// rights, then its login pose, which is what makes it an active presence for
/// `can_delete` and `can_take` (`frame.rs` 36187, 36479). The answer is the
/// viewer's feed, so the run can read the packets the departure sent it.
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
                    first_name: "End".into(),
                    last_name: "Proof".into(),
                    title: String::new(),
                    visual_params: vec![1],
                    texture: vec![2],
                    height: 1.9,
                    hover: 0.0,
                }),
                teleport_flags: 1 << 7,
                rights: DeleteRights::default(),
                viewer_god: false,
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
/// `None` (`frame.rs` 8960-8966), which is what the two legs' premises read.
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

/// Collect until `want(notes)` or the bound, panicking with what arrived so a
/// stalled flow says where it stalled.
fn collect_until(
    rx: &mpsc::Receiver<RegionNote>,
    notes: &mut Notes,
    want: impl Fn(&Notes) -> bool,
    bound: Duration,
    what: &str,
) {
    let until = Instant::now() + bound;
    while !want(notes) {
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "{what}: said alpha {} and omega {} of the {} each, with {} ran entries",
            notes.count(SUBJECT_LINE),
            notes.count(NEIGHBOUR_LINE),
            TICKS_BEFORE,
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
            state.map(|(name, queue)| format!("{name}, queue {queue}"))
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
fn wait_end(
    frame: &TerrainFrame,
    rx: &mpsc::Receiver<RegionNote>,
    notes: &mut Notes,
    item: Uuid,
    bound: Duration,
    what: &str,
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
             While the run waited the object said {} {:?} and the neighbour {} {:?}: an end that \
             never landed leaves the object speaking",
            state.map(|(name, queue)| (name, queue)),
            notes.count(SUBJECT_LINE),
            SUBJECT_LINE,
            notes.count(NEIGHBOUR_LINE),
            NEIGHBOUR_LINE,
        );
    }
}

/// The take-copy refusals the viewer was sent, as text. A refused copy answers
/// with `No permission to take copy object <name>` (`Scene.cs` 2997-3013), and
/// a refusal leaves the prim in the scene exactly as an admitted one does — so
/// without this the take copy leg would pass on a refusal, and the leg would
/// prove nothing about the end of an object's scripts.
fn take_copy_alerts(feed: &ViewerFeed) -> Vec<String> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Alert(text) => Some(text),
            _ => None,
        })
        .filter(|text| text.contains("take copy"))
        .collect()
}

/// The departure the leg raises, through the frame's inbound queue.
fn depart(frame: &TerrainFrame, agent: Uuid, local: u32, leg: Leg) {
    match leg {
        Leg::Delete => {
            // The plain delete: the trash setting off, as the no-trash path
            // needs, and as the pin's own `DeleteToInventory` branch decides
            // at 2962.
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

/// One leg's whole run.
fn run(leg: Leg) {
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

    match leg {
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
            assert_eq!(
                frame.local_id_of_uuid(Uuid::from_u128(SUBJECT_UUID)),
                Some(local),
                "the take copy removed the subject's group; the pin's `TakeCopy` leaves the prim in the scene"
            );
            assert!(
                held(&frame, subject, "the subject after the take copy").is_some(),
                "the take copy released the subject's session; the pin's `TakeCopy` leaves the prim and its scripts in the scene"
            );
            assert!(
                held(&frame, neighbour, "the neighbour after the take copy").is_some(),
                "the take copy released the neighbour's session"
            );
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
            );
            // The premise, read after the end landed: the group left the
            // scene, as `DeleteGroupFromScene` removes it, and a removed part
            // is hidden. The end is recorded inside the removal, so by now the
            // part has gone.
            assert_eq!(
                frame.local_id_of_uuid(Uuid::from_u128(SUBJECT_UUID)),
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
        }
    }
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
    // Taken once and held: `take_avatar_packets` drains the feed, so a second
    // call in the message would answer empty and hide the refusal.
    let refused = take_copy_alerts(&feed);
    assert!(
        refused.is_empty(),
        "{}: the take was refused — {refused:?}",
        leg.name()
    );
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