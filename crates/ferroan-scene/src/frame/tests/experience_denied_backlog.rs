// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q721's review FIX 5: the `experience_permissions_denied` post the script
//! thread's **shared** command queue refused, held and re-offered.
//!
//! `Scene::post_experience_denied` has three arms and only one of them was
//! witnessed anywhere in the tree before this file. `None` — a hand-built scene
//! whose script clock holds `FrameScriptClock::idle()` and therefore no thread —
//! is every other case in `frame/tests/experience_revoke.rs`, and
//! `frame/tests/experience_revoke_frame.rs`'s four cases all reach
//! `Some(Ok(()))` because a frame that is running has a thread that is taking
//! commands. The third arm, `Err(ScheduleError::Backlog)`, is the one `frame.rs`'s
//! revocation walk actually meets in production: 707-708 have already cleared the
//! item's two permission words by the time 712-715 posts, a cleared item no
//! longer answers 675's mask equality, so no later walk re-posts it, and a
//! refusal that dropped the post would lose the event for good.
//!
//! The runs below drive that arm through the production doors and nothing
//! else. There is no call into `hold_experience_denial` or
//! `post_experience_denied` — both are private to
//! `frame/scene_experience_revoke.rs` and this file is not a descendant of it — so
//! a denial gets into the held list only by a real walk ending a real grant, and
//! gets out only by `Scene::experience_denials_due` re-offering it to a real
//! `ScriptThread`.
//!
//! The state the runs stand on is built the way a wedged thread builds it, with
//! the seam the scripting crate already offers for it. A real
//! [`ScriptThread`] holds a real region-start session for the item; the worker is
//! parked **inside one command** by `ScriptThread::hold_worker`, the same
//! `test-hooks` hook
//! `frame/tests/script_end_post_replay.rs`'s `park_and_fill` uses and for the
//! same reason; and the command queue is filled to
//! [`COMMAND_QUEUE`](ferroan_scripting::COMMAND_QUEUE) with real posts naming an
//! item the thread holds no session for, so each filler is dropped by the
//! worker's own "an item the thread does not hold" arm and costs the queue
//! nothing but its slot. The premise that the queue is full when the walk posts
//! is then witnessed by the run itself and not by a counter: the held list grows
//! only on a `Backlog`, and a walk whose post was admitted leaves it empty.
//!
//! What each run witnesses, and what a wrong implementation does instead:
//!
//! - the first run holds **one** refusal, reads the three words back off the
//!   held row — the item, the agent and the reason 704 chose for the parcel
//!   cause, which is 17 and not the block cause's 4 — and then reads the stored
//!   grant, which is **already cleared**. That pairing is the whole reason the
//!   list exists: the walk has done its half and the post has not, so a
//!   drop leaves a cleared grant and a script that never hears. The worker is
//!   then released, the tick's re-offer runs, and the session says the line its
//!   handler makes — the granter's key and the reason, which is the same pair
//!   `fixtures/experience/revoke.json`'s case 0 records at `events[0]` and which
//!   `frame/tests/experience_revoke_frame.rs`'s first case reads off the same
//!   recording through a running frame. A held denial that was never re-offered
//!   leaves the list at one and the sink with the entry line and nothing else; a
//!   re-offer that posted to a thread with no session says nothing either, and
//!   both are failures the run reports rather than silence it reads as a pass;
//! - the second run is the bound's figure, and it is the review's own shape
//!   measured rather than argued: **65** granted items on one part, no cache
//!   installed, so 666's intersection is empty and 677's test is true for every
//!   row, and one walk ends all 65 and posts 65 times against a queue that
//!   refuses every one. **All 65 denials are held** and **all 65 grants are
//!   cleared**, the last one read back by name because it is the one an earlier
//!   revision of this file left standing; the held rows are the first 65 items in
//!   the order the walk visits them, so an eviction that dropped the head leaves
//!   the wrong set and a hold that dropped the post leaves a shorter list. The
//!   figure `EXPERIENCE_DENIED_PENDING` is crossed and reported, not enforced.
//! - the third run is the mark that bounds the list: one item re-granted between
//!   two walks and denied again is **not held twice**, which is what keeps the
//!   list as long as the number of items the region holds and not as long as the
//!   number of times a block was repeated while the thread was wedged.
//!
//! The readout is read as a delta of `ferroan_diag`'s
//! `region.experience-denied-pending` high-water counter, and the delta is sound
//! here where it is not sound elsewhere: that id has exactly one reporter in the
//! tree — `Scene::report_experience_denials_held`, called from the walk's `Walked`
//! exit — and of the runs in this file only the second one holds past the figure
//! `observe` warns at, so exactly one of them moves the counter. The runs share
//! the counter, which is why the second reads `before + 1` and not an absolute.
//! The held list itself is the scene's own and belongs to each run alone, which is
//! the rule `frame/tests/script_end_post_replay.rs` states at its own head.
//!
//! What no run here witnesses is the pin's own depth. The pin's `PostEvent`
//! (`PhloxExecutionScheduler.cs` 757 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) enqueues on an unbounded
//! `Queue<PendingEvent>` and cannot refuse, so there is no state in which the pin
//! holds a denial for a later offer; the only depth it tests is the recipient
//! script's own runtime queue at dequeue (1828, `MAX_EVENT_QUEUE_DEPTH` 64), where
//! the event is dropped and logged. Ferroan's refusal is a different bound on a
//! different thing, and
//! [docs/limits/region.experience-denied-pending.md](../../../../../docs/limits/region.experience-denied-pending.md)
//! records the difference and the reason the refusal is retried rather than
//! copied.
//!
//! [entry](../../../entries/frame-experience-denied-backlog.md)

use super::{Scene, arm_initial, arrive_in, open_viewer_flags, scene_with_group};
use crate::experience_revoke::EXPERIENCE_GRANT_MASK;
use crate::frame::scene_experience_revoke::EXPERIENCE_DENIED_PENDING;
use crate::parcels::ParcelMap;
use crate::{RevokeWalk, XP_ERROR_NOT_PERMITTED_LAND};
use ferroan_scripting::{
    COMMAND_QUEUE, EngineLayout, RanEvent, RegionNote, RegionSink, ScriptThread, ScriptUnload,
    StartRouting,
};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use uuid::Uuid;

// ---- The ids the runs share ----

/// The ids of the runs, in Q721's 0x721 block and past every id
/// `frame/tests/experience_revoke.rs` (0x7210_0001-0x7210_0051) and the region's
/// `experience_caps` runs (0x7210_0200, 0x7210_0300) carry, so no two runs in the
/// tree share one.
const PART: u128 = 0x7210_0401;
const ASSET: u128 = 0x7210_0402;
/// The id the fillers name. No session is ever held for it, so each filler is
/// dropped by the worker's own "an item the thread does not hold" arm, as the
/// pin's `PostScriptEvent` drops one.
const FILLER: u128 = 0x7210_0403;
const AGENT: u128 = 0x7210_0411;
const OWNER: u128 = 0x3333;
/// The first item's and the first Experience's id. The bound run counts up from
/// each, so its 65 rows are 65 distinct items over 65 distinct Experiences and no
/// two of them can stand in for another.
const FIRST_ITEM: u128 = 0x7210_0421;
const FIRST_EXPERIENCE: u128 = 0x7210_0481;

/// Where the avatar stands for every run: the middle of the 256 m region, which
/// `frame/tests/experience_revoke.rs`'s `STILL` doc works out lands in the **east**
/// half. No run puts an access row in either half, so which half it is cannot
/// change any answer — 662 reads the parcel and finds nothing in it, and 666's
/// intersection is the estate's two lists, which are empty.
const STANDING: [f32; 3] = [128.0, 128.0, 25.0];

/// The bound on the worker reaching the park, on the queue taking a re-offer and
/// on the session saying the denial. All three are a thread hand-off and not a
/// wait for work: the parked worker is already inside its command, the fillers
/// are 64 drops, and `frame/tests/script_end_post_replay.rs` carries the same
/// figure for the same three waits.
const BOUND: Duration = Duration::from_secs(30);

/// The script the session runs. It says one line from its `state_entry`, so the
/// sink's liveness is witnessed **before** the denial and a silence afterwards is
/// a verdict and not a dead channel; and it declares the handler 712-715's post
/// reaches. Without that declaration the thread's own arm
/// (`ferroan-scripting`'s `thread.rs` 11678-11681, which admits a post only for a
/// session that is started, `general_enable`, not `paused` and handles the
/// event) drops it, and a run asserting "nothing was said" would pass for the
/// wrong reason.
///
/// The two lines the handler makes are the pin's own 712-715 payload — the agent
/// as a key and the reason as an integer — rendered the way LSL renders them, and
/// the same pair `fixtures/experience/revoke.json`'s case 0 records at
/// `events[0]`.
const SOURCE: &[u8] = b"default {\
    state_entry() { llSay(0, \"armed\"); }\
    experience_permissions_denied(key agent_id, integer reason) {\
        llSay(0, (string)agent_id + \" \" + (string)reason);\
    }\
}";
const ARMED: &[u8] = b"armed";

fn item_at(index: u128) -> Uuid {
    Uuid::from_u128(FIRST_ITEM + index)
}

fn experience_at(index: u128) -> Uuid {
    Uuid::from_u128(FIRST_EXPERIENCE + index)
}

fn agent() -> Uuid {
    Uuid::from_u128(AGENT)
}

// ---- The scene ----

/// One admitted part carrying `count` LSL rows, every row granted by the agent
/// under [`EXPERIENCE_GRANT_MASK`] for its own Experience, and the avatar landed
/// where 658 reads a position.
///
/// The shape is `frame/tests/experience_revoke.rs`'s `revoke_scene` with two
/// differences, and both are the runs' point. The grant is the one 675's
/// **equality** picks up, so 677's nested test is reached by every row. And no
/// cache is installed, which is the pin's 664 `ContainsKey` false branch and the
/// state a region with no `[Experience]` section is in: 666's intersection is then
/// empty, 677's test is true for every row, and **one walk ends every grant and
/// posts once per item**. That is what makes the report reachable from the walk
/// itself rather than from a private door — 65 rows, 65 ends, 65 posts, one
/// queue — and it is why no run below installs a stand-in cache the way
/// `experience_revoke.rs`'s nineteen cases do.
fn granted_scene(count: u128) -> Scene {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(PART);
    part.owner_id = Uuid::from_u128(OWNER);
    part.name = "Q721 denied-post part".to_owned();
    for index in 0..count {
        let mut item = crate::xml::blank_item(1);
        item.item_id = item_at(index);
        item.inv_type = crate::region_start::INV_TYPE_LSL;
        item.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        item.running = true;
        item.perms_granter = agent();
        item.perms_mask = EXPERIENCE_GRANT_MASK;
        item.experience_id = experience_at(index);
        part.items.push(item);
    }
    let mut scene = scene_with_group(vec![part]);
    // 658 asks for the land under the presence's position and 662 dereferences
    // the `LandData` it answers, so both the presence and the map have to exist:
    // a scene with neither ends at 658 with [`RevokeWalk::NoPresence`] and posts
    // nothing at all, which would make every run pass on a walk that never ran.
    // No access row in either half means the estate's two lists are the whole of
    // what 666 can return, and they are empty.
    scene.parcels = Some(Arc::new(ParcelMap::test_east_west(
        Uuid::from_u128(OWNER),
        0,
    )));
    let (_feed, _open) = open_viewer_flags(&mut scene, agent(), true, 1 << 7);
    arrive_in(&mut scene, agent(), STANDING);
    arm_initial(&mut scene, agent());
    scene
}

/// The stored item's grant, read back after a walk: the granter and the mask 705
/// read before 707-708 clear them.
fn grant_of(scene: &Scene, index: u128) -> (Uuid, i32) {
    let local = scene
        .objects
        .root_of_uuid(Uuid::from_u128(PART))
        .expect("the stored part resolved");
    scene
        .objects
        .part_item_grant(local, item_at(index))
        .expect("the item carries a grant row")
}

// ---- The script thread ----

/// Hold a real region-start session for `item` on a real [`ScriptThread`], and
/// hand back the thread and the sink's reader.
///
/// The session is held **before** the worker is parked, and the order is the one
/// `frame/tests/script_end_post_replay.rs`'s `hold_one` runs and for the reason
/// its doc gives: `hold_worker`'s hold is admitted on the mailbox and not on the
/// command queue, so it takes the next command the worker reaches, and a start
/// posted after the park would wait behind the fillers for a thread that is not
/// taking commands. The start's own answer is asserted, and so is the session
/// being held, because a denial posted to an item the thread holds no session for
/// is dropped at 11678 and the run below would read that silence as the hold it
/// is trying to witness.
fn held_thread(item: Uuid) -> (Arc<ScriptThread>, mpsc::Receiver<RegionNote>) {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let (tx, notes) = mpsc::channel();
    let sink: RegionSink = Box::new(move |moved| {
        let _ = tx.send(moved);
    });
    let routing = StartRouting {
        object: Uuid::from_u128(PART),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };
    let started = thread.region_start(
        item,
        Uuid::from_u128(ASSET),
        SOURCE,
        0,
        true,
        sink,
        routing,
        None,
    );
    assert!(started.is_ok(), "the region start is admitted: {started:?}");
    assert!(
        thread
            .session_state(item)
            .expect("the thread answers")
            .is_some(),
        "the session is held before the run parks the worker"
    );
    (thread, notes)
}

/// Park the worker inside one command and fill the shared command queue to
/// [`COMMAND_QUEUE`] with real posts, so the next post comes back
/// `ScheduleError::Backlog` the way a wedged thread refuses it. The returned
/// sender is the release: the caller sends on it when it wants the worker back,
/// and dropping it ends the hold the same way.
fn park_and_fill(thread: &ScriptThread) -> mpsc::Sender<()> {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread
        .hold_worker(entered_tx, release_rx)
        .expect("the hold is admitted on the mailbox, not the command queue");
    entered_rx
        .recv_timeout(BOUND)
        .expect("the worker reaches the park");
    // The fillers name an item the thread holds no session for, so the decision
    // the worker makes for each of them is `unmarked` and that is what they
    // carry. No probe post is made here: the walk's own post **is** the probe, and
    // the run's first assertion — the held list grew — is the reading of it. A
    // queue that had room would admit the post and leave the list empty, which
    // fails the run for the right reason rather than through a second post that
    // costs a slot the bound run needs.
    let filler = ScriptUnload::unmarked(Uuid::from_u128(FILLER));
    for _ in 0..COMMAND_QUEUE {
        thread
            .end_scripts(&[filler])
            .expect("the fillers are admitted while the queue has room");
    }
    release_tx
}

// ---- What the sink handed over ----

/// Everything the session said on channel 0, and the completions the drive
/// reported.
#[derive(Default)]
struct Heard {
    says: Vec<String>,
    ran: Vec<(RanEvent, bool)>,
}

impl Heard {
    /// The lines that are not the script's own entry line. The kill shout rides
    /// `DEBUG_CHANNEL` and not channel 0, and a fault or a kill panics the read
    /// below rather than landing here.
    fn denials(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|line| line.as_bytes() != ARMED)
            .cloned()
            .collect()
    }
}

fn take(heard: &mut Heard, note: RegionNote) {
    match note {
        RegionNote::Says(batch) => heard.says.extend(
            batch
                .iter()
                .filter(|say| say.channel == 0)
                .map(|say| String::from_utf8_lossy(&say.message).into_owned()),
        ),
        RegionNote::Ran(entries) => heard.ran.extend(entries),
        RegionNote::Fault(text) => panic!("the session faulted: {text}"),
        RegionNote::Killed { message } => panic!("the script was killed: {message}"),
    }
}

/// Read the sink until `until` holds, panicking on a fault, a kill or a silence
/// that outlasts `wait`. The disconnect arm is what keeps a silence a witness: a
/// sink whose sender was dropped says nothing because nothing can be said, and a
/// run that read that as "no denial arrived" would pass under a mutation that
/// lost the post entirely.
fn hear(
    notes: &mpsc::Receiver<RegionNote>,
    until: impl Fn(&Heard) -> bool,
    wait: Duration,
    what: &str,
) -> Heard {
    let mut heard = Heard::default();
    let deadline = Instant::now() + wait;
    loop {
        if until(&heard) {
            return heard;
        }
        assert!(
            Instant::now() < deadline,
            "{what} did not arrive within {wait:?}"
        );
        match notes.recv_timeout(Duration::from_millis(50)) {
            Ok(note) => take(&mut heard, note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("{what}: the sink's sender was dropped, so its silence witnesses nothing")
            }
        }
    }
}

/// The high-water count `region.experience-denied-pending` has reported so far.
///
/// A delta and not an absolute, for the reason this file's head states: the id
/// has one reporter in the tree, so no other test in this binary moves it, but the
/// count is process-global and an absolute would still be a figure this run did
/// not choose. The action is `high-water` and not `refuse` because nothing is
/// refused any more — the frame holds the denial and reports the occupancy.
fn limit_hits() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"high-water\"}} ",
        ferroan_diag::REGION_EXPERIENCE_DENIED_PENDING
    );
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.trim().parse().ok())
        .unwrap_or(0)
}

// ---- The runs ----

/// Q721's review FIX 5, first half: a denial the full command queue refused is
/// **held**, its three words survive the hold, the grant is already gone, and the
/// re-offer on a released worker delivers it.
///
/// The mutation this reddens is the `hold_experience_denial` call in
/// `post_experience_denied`'s `Backlog` arm: without it the post is dropped, the
/// list stays empty, the first assertion fails, and the run never reaches the
/// re-offer. A hold that evicted the head, or that kept the words in the wrong
/// order — the reason as the item, say — fails the three reads below, and a
/// re-offer that posted to a thread with no session, or that popped the head
/// before the post was admitted, fails the last two.
#[test]
fn a_denial_the_full_command_queue_refused_is_held_and_is_re_offered_once_it_drains() {
    let mut scene = granted_scene(1);
    let (thread, notes) = held_thread(item_at(0));
    scene.script_clock.thread = Some(Arc::clone(&thread));
    let release = park_and_fill(&thread);

    // 658's presence, 662's parcel, 666's empty intersection and 677's true: the
    // walk ends the one grant and 712-715 posts the denial, which the full queue
    // refuses. `via_agent` is false and `blocked` is nil, which is the parcel
    // entry's cause and the reason 17's.
    let walked = scene.update_script_experience_perms(agent(), false, Uuid::nil());
    assert_eq!(
        walked,
        RevokeWalk::Walked,
        "the walk ran to the end of the part, so what it left is a refused post and not a stopped walk"
    );
    assert_eq!(
        scene.experience_denials.len(),
        1,
        "the refused post is held and not dropped: 707-708 have already cleared \
         the grant, so a dropped post is lost for good"
    );

    // The three words 712-715's post carries, read off the held row.
    let held = scene.experience_denials[0];
    assert_eq!(
        held.item,
        item_at(0),
        "the held denial names the item whose grant ended"
    );
    assert_eq!(
        held.agent,
        agent(),
        "the held denial names the agent whose parcel entry ended it"
    );
    assert_eq!(
        held.reason, XP_ERROR_NOT_PERMITTED_LAND,
        "the parcel cause's reason is 17, the pin's `XP_ERROR_NOT_PERMITTED_LAND`, \
         and not the block cause's 4"
    );

    // The grant is gone even though the post is not, and that pairing is the
    // whole reason the list exists.
    let (granter, mask) = grant_of(&scene, 0);
    assert_eq!(
        (granter, mask),
        (Uuid::nil(), 0),
        "707-708 cleared the grant before the post, so a second walk cannot \
         re-post it and the held row is the only record left"
    );

    // The re-offer. The worker is released first, because the fillers hold the
    // queue until it takes them and a re-offer against a still-full queue is
    // refused again — which is the second run's case and not this one's. The loop
    // is the frame's own tick and not a wait: `experience_denials_due` stops at
    // the first refusal and leaves the head standing, so the offer is repeated
    // until the queue takes it, up to the bound.
    release.send(()).expect("the worker is released");
    let started = Instant::now();
    loop {
        scene.experience_denials_due();
        if scene.experience_denials.is_empty() {
            break;
        }
        assert!(
            started.elapsed() < BOUND,
            "the held denial was never re-offered: the queue took no post within {BOUND:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }

    // What the delivery looks like on the sink: the handler's own say and the
    // completion the drive reported, both present. The two ride separate notes and
    // the order between them is not fixed, so the read waits for both and not for
    // the first — the same admission
    // `frame/tests/experience_revoke_frame.rs`'s `delivered` states.
    let expected = format!("{} {}", agent(), XP_ERROR_NOT_PERMITTED_LAND);
    let heard = hear(
        &notes,
        |heard| {
            !heard.denials().is_empty()
                && heard
                    .ran
                    .iter()
                    .any(|(event, _)| *event == RanEvent::ExperiencePermissionsDenied)
        },
        BOUND,
        "the re-offered denial",
    );
    assert_eq!(
        heard.denials(),
        vec![expected],
        "the session said the granter's key and the reason, which is 712-715's \
         payload and case 0 of fixtures/experience/revoke.json's `events[0]`"
    );
    assert!(
        heard.ran.iter().any(
            |(event, succeeded)| *event == RanEvent::ExperiencePermissionsDenied && *succeeded
        ),
        "the drive reported the denial as run and not as skipped"
    );
}

/// Q721's review FIX 5, second half, and the review's FIX on the denial bound:
/// the figure is a report and not a capacity, and **every grant a walk answered as
/// done has ended**.
///
/// 65 granted items, one walk, one queue that refuses every post. All 65 denials
/// are held — one per item, under the mark — and all 65 grants are cleared, the
/// last one read back by name because it is the row an earlier revision of this
/// file left standing while the walk still answered `Walked` and the PUT still
/// answered 200.
///
/// The mutations this reddens are three, and the middle one is the shape this file
/// used to assert as correct. A hold that dropped the post instead of holding it
/// fails the length and the set. An eviction that dropped the head leaves 64 rows
/// and the wrong set, so the set is compared and not the count alone. And the
/// bound asked **before** the clear — FIX C's shape — leaves the count and the set
/// reading right for the first 64 while the 65th keeps the granter and mask it
/// started with, which only `the_last_row` read below can see; the review's probe
/// is exactly that, 65 items each of its own Experience, all 65 walks answered
/// `Walked`, and the last item still holding the avatar after the queue had drained
/// and a parcel entry had run.
///
/// The readout is a fourth witness and not the first: a walk that reported nothing
/// would pass every assertion above it, and a walk that reported 65 times for one
/// pass would fail the delta.
#[test]
fn every_grant_the_walk_ended_is_cleared_and_every_refused_post_is_held() {
    let count = (EXPERIENCE_DENIED_PENDING + 1) as u128;
    let mut scene = granted_scene(count);
    let (thread, _notes) = held_thread(item_at(0));
    scene.script_clock.thread = Some(Arc::clone(&thread));
    let release = park_and_fill(&thread);
    let before = limit_hits();

    let walked = scene.update_script_experience_perms(agent(), false, Uuid::nil());
    assert_eq!(
        walked,
        RevokeWalk::Walked,
        "the walk ran to 698, so every grant it found is one it ended"
    );
    assert_eq!(
        scene.experience_denials.len(),
        EXPERIENCE_DENIED_PENDING + 1,
        "all {count} refused posts are held: the figure {:?} is what the walk \
         reports past, and not a capacity that turns a clear into a no-op",
        EXPERIENCE_DENIED_PENDING
    );

    // The held rows are all 65 items, in the order the walk visits them.
    // `StoredScene::live_roots` answers sorted local ids and `part.items` is
    // walked in order, so the order is the one `update_script_experience_perms`
    // offers the posts in.
    let held: Vec<Uuid> = scene
        .experience_denials
        .iter()
        .map(|row| row.item)
        .collect();
    let expected: Vec<Uuid> = (0..count).map(item_at).collect();
    assert_eq!(
        held, expected,
        "the held denials are all {count} items and not some shorter run of them"
    );
    assert!(
        scene
            .experience_denials
            .iter()
            .all(|row| row.agent == agent() && row.reason == XP_ERROR_NOT_PERMITTED_LAND),
        "every held row carries the same three words the walk posted"
    );

    // Every grant is gone, the first row and the last one alike. 707-708 cleared
    // each of them before 712 posted, and no queue state may leave one standing.
    //
    // What these two read is the **end state** of `end_experience_grant` and not
    // which of its writes produced it, and the difference is measured: deleting
    // the 707-708 clear alone leaves both green, because the 718 leg reaches
    // `scene_permissions::end_permissions` and its `end_item_grant` writes the
    // same two words to zero under `ALL_PERMISSIONS`. The pin does both, so both
    // stay, and the defect these two are here to catch is the one the review
    // named — a walk answered as done with a grant still standing. Nothing in
    // `end_experience_grant` returns ahead of the clear now that this FIX took
    // the `denial_slot_free` test out of it, so the mutation that reddens this
    // test is putting one back: measured, that fails at the held count one
    // assertion earlier and the run stops there at 64 against 65, before either
    // of these two runs.
    let (first_granter, first_mask) = grant_of(&scene, 0);
    let (last_granter, last_mask) = grant_of(&scene, count - 1);
    assert_eq!(
        (first_granter, first_mask),
        (Uuid::nil(), 0),
        "a row whose denial was held had its grant cleared, as 707-708 does"
    );
    assert_eq!(
        (last_granter, last_mask),
        (Uuid::nil(), 0),
        "the last row's grant was cleared too: a walk answered as done ends every \
         grant it reached, and the review's probe is the row this leaves standing \
         when the bound is asked before the clear"
    );

    // The mark is what bounds the list, and it holds one row per item and no more.
    assert_eq!(
        scene.experience_denial_items.len(),
        EXPERIENCE_DENIED_PENDING + 1,
        "one mark per held denial"
    );

    // The figure was crossed and reported exactly once: `observe` warns on the
    // crossing and not again until the list falls back below it, and one walk is
    // one crossing.
    assert_eq!(
        limit_hits(),
        before + 1,
        "the walk left no readout under region.experience-denied-pending, or left \
         more than one for one pass"
    );

    release.send(()).expect("the worker is released");
}

/// Q721's review FIX on the denial bound: the mark that keeps the held list as
/// long as the number of items the region holds and not as long as the number of
/// times a block was repeated while the script thread was wedged.
///
/// Two granted items, one walk that ends both and holds both, then the **first**
/// item's grant re-established through the one writer 707-708's clear goes
/// through — which is what an answered `llRequestPermissions` does — and a second
/// walk that ends it again. The list is still two rows: the item already owed one,
/// so the second denial is not held beside it. Without the mark the list would be
/// three, and a script that repeated the cycle while the queue stayed full would
/// grow it without limit.
///
/// The walk that ends the second grant is the one the review's recovery sentence
/// claimed could not happen: an ordinary mask reaches 682 only with `via_agent`
/// and the blocked id, but 675's mask equality carries neither, so the parcel
/// entry's `false` and `UUID.Zero` reach it and re-derive the grant's end. That is
/// the difference between this run and the one that made the old sentence true.
#[test]
fn an_item_that_already_owes_a_denial_is_not_held_a_second_time() {
    let count: u128 = 2;
    let mut scene = granted_scene(count);
    let (thread, _notes) = held_thread(item_at(0));
    scene.script_clock.thread = Some(Arc::clone(&thread));
    let release = park_and_fill(&thread);

    let walked = scene.update_script_experience_perms(agent(), false, Uuid::nil());
    assert_eq!(walked, RevokeWalk::Walked, "the first walk ran to 698");
    assert_eq!(
        scene.experience_denials.len(),
        2,
        "both denials are held, one per item"
    );

    // The re-grant, through the one writer the clear at 707-708 uses.
    let local = scene
        .objects
        .root_of_uuid(Uuid::from_u128(PART))
        .expect("the stored part resolved");
    scene
        .objects
        .set_item_grant(local, item_at(0), agent(), EXPERIENCE_GRANT_MASK)
        .expect("the stored item carries a grant row");
    let (granter, mask) = grant_of(&scene, 0);
    assert_eq!(
        (granter, mask),
        (agent(), EXPERIENCE_GRANT_MASK),
        "the re-grant stands before the second walk, so 675's equality takes it"
    );

    let walked = scene.update_script_experience_perms(agent(), false, Uuid::nil());
    assert_eq!(walked, RevokeWalk::Walked, "the second walk ran to 698");
    assert_eq!(
        scene.experience_denials.len(),
        2,
        "the item that already owed a denial is not held twice, so the list is as \
         long as the items the region holds and not as long as the blocks repeated"
    );
    assert_eq!(
        scene.experience_denial_items.len(),
        2,
        "the mark went with neither row: both items still owe their script one"
    );
    let (granter, mask) = grant_of(&scene, 0);
    assert_eq!(
        (granter, mask),
        (Uuid::nil(), 0),
        "the re-granted item was ended again, as 707-708 does whatever the queue did"
    );

    release.send(()).expect("the worker is released");
}
