// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q915's task-inventory move at the frame's own door: the circuit's post and
//! the row's fate at the completion — the cases the independent review's Q915
//! item marked FIX (`codex-review-auto-20261230-1316.md`), each driven over the
//! production doors [`TerrainFrame::move_task_inventory`] (the post the
//! circuit's `HandleMoveTaskInventory` invokes) and
//! [`TerrainFrame::move_task_item_done`] (the post the region's worker makes),
//! with no worker running, as `replay_move_task_case` drives it.
//!
//! The pin's completion re-reads are the shape of both: `RemoveNonCopyTaskItemFromPrim`
//! (2028-2047) reads the row, the bypass flag and the copy mask at
//! 2030/2034/2036 — after the add at 2067, when the completion runs, and not
//! when the drag was admitted — so a script's mask write (`llSetInventoryPermMask`,
//! the Q448 door) landing between the two changes the answer.
//!
//! What these cases cannot witness is the worker's half — the service add, the
//! resolved zero folder and the (267) over it — which is the region's live
//! test's, `a_packet_288_over_a_real_circuit_is_answered_and_taken_out_of_the_
//! prim`'s sibling in `crates/ferroan-region/src/main.rs`.

use super::*;
use crate::client_flags::OBJECT_MANIPULATE;
use crate::objects::InventoryItem;
use crate::terse::ViewerFeed;
use ferroan_scripting::scene_ids::SCENE_SET_INVENTORY_PERM_MASK;
use ferroan_scripting::{SceneArgs, SceneOwner, SessionId};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// The longest the replay waits for the frame's answer, the login's wake and
/// the completion's application.
const WAIT: Duration = Duration::from_secs(30);

// ── The row's own pinned ids, in its 915 block's space ──────────────────────

const MOVE_PART: u128 = 0x915_0101;
const MOVE_OWNER: u128 = 0x915_0001;
const MOVE_ROW_A: u128 = 0x915_0010;
/// The second distinct row the departure case drags, as the review checked the
/// fix with two distinct non-copy items: a deferred drag re-run against a row the
/// first move did not take would otherwise find its own row gone and post nothing,
/// hiding the job the departed viewer must not be given.
const MOVE_ROW_B: u128 = 0x915_0011;
/// The third distinct row, the one the seated circuit defers behind its own move
/// while the departed circuit's move is still out (Q915's design, point 4). It is
/// a third row and not [`MOVE_ROW_B`] again because the case turns on the deferred
/// drag *surviving* a completion that is not its own: a drag deferred against a
/// row some other completion removes would find its own row gone at 2098 either
/// way and post nothing, hiding the difference.
const MOVE_ROW_C: u128 = 0x915_0012;
const MOVE_ASSET: u128 = 0x915_0020;
const MOVE_FOLDER: u128 = 0x915_0030;
/// The group the membership cases deed the part to: 2292-2293 answers only a
/// group deeded to its own owner, so the part's owner and its group are this one
/// uuid, and the stranger is a third party to both.
const MOVE_GROUP: u128 = 0x915_0040;
/// The viewer the membership cases drag as: neither the part's owner, nor an
/// administrator, nor a member until a push names the group for them.
const MOVE_STRANGER: u128 = 0x915_0050;
/// The replacement circuit's seat owner (Q915's design, points 2 and 3): a view
/// child seated for the same agent under this owner takes the seat from the
/// departing circuit, so the departing circuit's owner-checked removal is refused
/// and the queue its drags were building leaves with the seat it belonged to.
const MOVE_REPLACEMENT: u128 = 0x915_0060;
/// The admission generation of the circuit a case's viewer is seated by, and the
/// one its 288s carry (Q915's design, point 1). The region makes one per admission
/// (`simulation.rs` 1279-1345), the receiving circuit stamps it into the post
/// before it leaves and the frame compares it against the generation it seated,
/// refusing a drag from any other. A literal in its own right for the reason
/// [`TASK_MOVE_ROW_QUEUED`] is: a case that took the seated generation from the
/// drags it posted could not see the comparison stop happening, because both sides
/// would move together. A stale drag reuses this one — the generation that has left
/// the seat is the one it still carries.
const MOVE_CIRCUIT: u128 = 0x915_0070;

/// 2034-2036's locked shape: Move and Transfer, no Copy. The completion's
/// test reads exactly this bit, so the row's other words ride along with it
/// and the case turns on the one the pin reads.
const LOCKED: u32 = ferroan_types::PERM_MOVE | ferroan_types::PERM_TRANSFER;
/// The same word with 2305-2306's Copy bit: a copyable row stays in the part.
const COPYABLE: u32 = LOCKED | ferroan_types::PERM_COPY;

/// The number of drags one seated circuit may stack behind the one move in
/// flight, as `docs/limits/region.task-move-queued.md` documents it: "16 queued
/// drags per seated circuit". This is a literal and not a read of
/// [`crate::frame::TASK_MOVE_QUEUED`],
/// and the difference is the point: a case that takes its own loop bound from the
/// constant it is checking cannot see the constant move, because raising the
/// constant raises the queue and the number of deferred drags with it. The
/// mutation that raised [`crate::frame::TASK_MOVE_QUEUED`] to 32 would have
/// deferred 32, refused the 33rd and left the suite green until this literal went
/// in; the case below asserts the two agree, so a move off the row's number fails
/// there by name.
const TASK_MOVE_ROW_QUEUED: usize = 16;

fn part_uuid() -> Uuid {
    Uuid::from_u128(MOVE_PART)
}

fn owner_uuid() -> Uuid {
    Uuid::from_u128(MOVE_OWNER)
}

fn row_uuid() -> Uuid {
    Uuid::from_u128(MOVE_ROW_A)
}

fn folder_uuid() -> Uuid {
    Uuid::from_u128(MOVE_FOLDER)
}

fn group_uuid() -> Uuid {
    Uuid::from_u128(MOVE_GROUP)
}

fn stranger_uuid() -> Uuid {
    Uuid::from_u128(MOVE_STRANGER)
}

/// The admission generation of the circuit [`move_viewer`] seats and
/// [`move_drag`] posts under (Q915's design, point 1).
fn circuit_uuid() -> Uuid {
    Uuid::from_u128(MOVE_CIRCUIT)
}

/// The generation a replacement view child takes the seat under.
fn replacement_uuid() -> Uuid {
    Uuid::from_u128(MOVE_REPLACEMENT)
}

/// One task-inventory row as the stored part carries it: `current` in the
/// row's own `CurrentPermissions` word — the word the gate's transfer arm,
/// 2034-2036's copy test and the completion's re-read all read — and
/// `everyone` in the word 2305-2306's fallback reads. The other mask words
/// ride at `current` so a fold has something coherent to fold. The asset type
/// and inventory type are the fixture row's (`asset_type` 3, `inv_type` 7);
/// nothing on the frame's path reads them, and the numbers stay the fixture's
/// so the two halves of the row's story agree.
fn move_row(item_id: u128, name: &str, owner: Uuid, current: u32, everyone: u32) -> InventoryItem {
    let mut row = crate::xml::blank_item(1_700_000_010);
    row.item_id = Uuid::from_u128(item_id);
    row.asset_id = Uuid::from_u128(MOVE_ASSET);
    row.name = name.to_owned();
    row.asset_type = 3;
    row.inv_type = 7;
    row.owner_id = owner;
    row.base_permissions = current;
    row.next_permissions = current;
    row.group_permissions = current;
    row.current_permissions = current;
    row.everyone_permissions = everyone;
    row
}

/// The frame the cases run in: one part carrying `rows`, deeded to
/// `part_owner` within `group`, the god-function key at `allow_god` and the
/// administrator rule answering for the part's owner when the key is on — the
/// edits builder's rule, installed in every frame, because the pin's seam
/// answers true when nothing is attached to it and a frame with no rule would
/// make every owner an administrator. Bypass is off in every frame, as the
/// oracle's permissions module reads `serverside_object_permissions` true
/// (`PermissionsModule.cs` 158) and the replay sets: 2276's arm stays out of
/// every case below.
fn move_frame(
    rows: Vec<InventoryItem>,
    part_owner: Uuid,
    group: Uuid,
    allow_god: bool,
) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.link_num = 1;
    part.name = "MovePart".to_owned();
    part.owner_id = part_owner;
    part.group_id = group;
    part.items = rows;
    let parcels = estate(part_owner);
    let rule_owner = part_owner;
    parcels.set_administrator(Arc::new(move |candidate| {
        allow_god && candidate == rule_owner
    }));
    let frame = TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        default_jolt_config().expect("the jolt config resolves"),
    )
    .expect("the frame builds");
    frame
        .set_allow_god_functions(allow_god)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the key installs");
    frame.set_bypass_permissions(false);
    frame
}

/// The row's part's local id.
fn move_local(frame: &TerrainFrame) -> u32 {
    frame
        .local_id_of_uuid(part_uuid())
        .expect("no live part carries the row's part")
}

/// One row of the stored part as the frame's scene reads it — the same
/// resolution the completion's re-read runs — and `None` for a row the part
/// no longer holds.
fn move_stored_row(frame: &TerrainFrame, item_id: Uuid) -> Option<InventoryItem> {
    frame
        .objects
        .script_part(move_local(frame))
        .expect("the part is not live")
        .items
        .iter()
        .find(|row| row.item_id == item_id)
        .cloned()
}

/// One viewer attached, logged in and arrived on the frame, with the attach's
/// and the login's own traffic drained — the replay's settle, so a case that
/// reads the mover's alerts later reads them clean. `generation` is the admission
/// generation of the circuit that carries the viewer's 288s (Q915's design,
/// point 1): the frame seats the viewer under it and refuses a drag from any other,
/// so a case that seated the viewer under the nil `login` leaves would agree with
/// nil drags on everything and witness nothing.
fn move_viewer(
    frame: &TerrainFrame,
    agent: Uuid,
    seat: [f32; 3],
    generation: Uuid,
) -> Arc<ViewerFeed> {
    let (_avatar, feed, _seeds) = attach(frame, agent);
    login_as(frame, agent, pose_at(seat), generation);
    frame
        .arrive(agent, pose_at(seat), EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_frames(frame, 6);
    let _ = wire_fulls_and_kills(&feed);
    let _ = feed.drain_properties(10_000);
    let _ = agent_alert_texts(&feed);
    feed
}

/// One 288 over the production door — the same post the circuit's
/// `HandleMoveTaskInventory` (`LLClientView.cs` 10643-10650) invokes — carrying
/// `generation`, the admission generation of the circuit it is posted from, as that
/// circuit stamps it before the post leaves (Q915's design, point 1) — and the
/// frames it takes to run.
fn move_drag(frame: &TerrainFrame, agent: Uuid, generation: Uuid, item_id: Uuid, folder: Uuid) {
    frame
        .move_task_inventory(agent, move_local(frame), item_id, folder, generation)
        .expect("the frame is running");
    wait_frames(frame, 3);
}

/// Everything the inbox holds now, in arrival order — the replay's drain, and
/// the assertion that holds nothing back: a job the frame posted but the drain
/// missed would make an empty assertion below lie.
fn move_jobs(
    inbox: &mut tokio::sync::mpsc::Receiver<crate::inventory_ops::OpJob>,
) -> Vec<crate::inventory_ops::OpJob> {
    let mut jobs = Vec::new();
    loop {
        match inbox.try_recv() {
            Ok(job) => jobs.push(job),
            Err(error) => {
                assert!(
                    matches!(error, tokio::sync::mpsc::error::TryRecvError::Empty),
                    "the inbox: {error}"
                );
                break;
            }
        }
    }
    jobs
}

/// One job out of the inbox, as the move-task job it is.
fn move_job(job: crate::inventory_ops::OpJob) -> crate::inventory_ops::MoveTaskItemJob {
    match job {
        crate::inventory_ops::OpJob::MoveTaskItem(job) => job,
        _ => panic!("a 288 drag admits a move-task job"),
    }
}

/// Complete one job by hand, the way the replay drives it: no worker runs in
/// these cases, so the completion the worker would post is posted here, and the
/// frame's next frames apply it. The post carries no decision — the frame
/// re-reads 2030-2036 over the row as the completion finds it.
fn move_complete(frame: &TerrainFrame, job: crate::inventory_ops::OpJob) {
    let job = move_job(job);
    frame
        .move_task_item_done(
            job.actor,
            job.local_id,
            job.item_id,
            job.slot,
            job.generation,
        )
        .expect("the frame is running");
    wait_frames(frame, 3);
}

/// One `llSetInventoryPermMask`-shaped scene call — the Q448 door, over the
/// frame's own request channel: field `index` of the item named `name`, set to
/// `value`. The handler does not read the call's item, so the drive carries
/// none, as a rezzed script's drive carries none. The answer is the void every
/// silent path and the write itself answer; a refusal by any of the handler's
/// three gates lands as the same void, so the cases below read the stored row
/// back rather than trusting the answer.
fn move_mask_write(frame: &TerrainFrame, name: &str, index: i32, value: u32) {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_SET_INVENTORY_PERM_MASK,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part_uuid()),
                item: None,
                args: SceneArgs {
                    texts: vec![name.as_bytes().to_vec()],
                    ints: vec![index, value as i32],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    let answer = rx.recv_timeout(WAIT).expect("the frame did not answer");
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the mask write answers the void"
    );
}

/// One (386)-shaped group-membership push over the production door — the
/// `Request::GroupPowersUpdated` arm, the pin's cache `Put` over the viewer's
/// copy — and the read-back that proves it landed. The frame's channel is FIFO,
/// so a read posted after the push answers after it: the push is applied before
/// the drag that follows reads the map through the gate.
fn move_group_push(frame: &TerrainFrame, agent: Uuid, powers: BTreeMap<Uuid, u64>) {
    frame
        .group_powers_updated(agent, powers.clone())
        .expect("the frame is running");
    assert_eq!(
        frame
            .group_powers_seen(agent)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the read-back answers"),
        Some(powers),
        "the push must land on the viewer's copy whole"
    );
}

// ── The completion's decision: the row as it stands at 2069 ─────────────────

/// The pin's `RemoveNonCopyTaskItemFromPrim` (2028-2047) reads the row, the
/// bypass flag and the copy mask at 2030/2034/2036 — after the add at 2067,
/// when the completion runs — and not when the drag was admitted. A script's
/// mask write (`llSetInventoryPermMask`, the Q448 door) landing between the
/// two therefore changes the answer: a row that gains Copy mid-flight stays in
/// the part, because 2034-2036's test over the then-current row is false.
/// Ferroan decided at admission and carried the decision in the job, so the
/// completion removed a row that had become copyable.
///
/// Red on the code before the finding: the completion removed the row.
#[test]
fn a_row_that_gains_copy_mid_flight_stays_in_the_part() {
    let frame = move_frame(
        vec![move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED)],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();

    move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the drag admits one job");

    // The mask write lands mid-flight: the row gains Copy. Field 1 is the
    // row's own `CurrentPermissions` word — the word 2034-2036 reads — and the
    // written word is the case's read-back, not the handler's answer: every
    // silent path answers the same void.
    move_mask_write(&frame, "card", 1, COPYABLE);
    let stored = move_stored_row(&frame, row).expect("the write leaves the row in");
    assert_eq!(
        stored.current_permissions, COPYABLE,
        "the mask write must land on the row's current word"
    );

    // The completion runs against the then-current row: a row that has gained
    // Copy stays, as 2034-2036's test over it is false.
    move_complete(&frame, jobs.remove(0));
    assert!(
        move_stored_row(&frame, row).is_some(),
        "the row gained Copy mid-flight, so the completion must leave it in the \
         part: 2034-2036's test is the row's Copy bit as it stands at 2069, and \
         Ferroan removed a row that had become copyable"
    );
}

/// The mirror: a row that loses Copy mid-flight leaves the part, because the
/// pin's test at 2034-2036 over the then-current row is true once the bit is
/// gone. Ferroan's carried decision was false — the row was copyable when the
/// drag was admitted — so the completion left a row the pin would have taken.
///
/// Red on the code before the finding: the completion left the row.
#[test]
fn a_row_that_loses_copy_mid_flight_leaves_the_part() {
    let frame = move_frame(
        vec![move_row(MOVE_ROW_A, "card", owner_uuid(), COPYABLE, LOCKED)],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();

    move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the drag admits one job");

    move_mask_write(&frame, "card", 1, LOCKED);
    let stored = move_stored_row(&frame, row).expect("the write leaves the row in");
    assert_eq!(
        stored.current_permissions, LOCKED,
        "the mask write must land on the row's current word"
    );

    move_complete(&frame, jobs.remove(0));
    assert!(
        move_stored_row(&frame, row).is_none(),
        "the row lost Copy mid-flight, so the completion must take it out of the \
         part: 2034-2036's test is the row's Copy bit as it stands at 2069, and \
         Ferroan kept a row the pin would have taken"
    );
}

// ── The gate's membership read: the service's answer at check time ──────────

/// `CanCopyObjectInventory`'s membership arm (2299-2300) is the group service's
/// answer for this agent **at the moment of the read** — `GroupMemberPowers`
/// (546-560) goes through `GroupsModule.GetMembershipData` (552) — but the
/// handler read the viewer's frozen login-rights map, which a mid-session
/// grant or revocation does not touch. Q876's facts door reads the viewer's
/// pushed group membership instead: the same map the (386) push replaces whole,
/// so a grant after login admits the stranger's drag.
///
/// The part is deeded to its own group (2292-2293's gate), the stranger is
/// neither its owner nor an administrator, and the row carries no Copy bit, so
/// the membership read is the only arm left between the drag and the job.
///
/// Red on the code before the finding: the grant admitted nothing — 0 jobs
/// where the pin's service answer admits one.
#[test]
fn a_group_grant_after_login_admits_the_strangers_drag() {
    let frame = move_frame(
        vec![move_row(MOVE_ROW_A, "card", group_uuid(), LOCKED, LOCKED)],
        group_uuid(),
        group_uuid(),
        false,
    );
    let stranger = stranger_uuid();
    move_viewer(&frame, stranger, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();

    // Before any push names the group, no membership answers false as 546-560's
    // null does and the drag is refused in silence — the refusal the replay's
    // `move-task-stranger-refused-ungrouped` records. The attach stored an empty
    // copy for the viewer, so this is the entry the push below replaces.
    move_drag(&frame, stranger, circuit_uuid(), row, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "with no membership the gate refuses, as 546-560's null answer does"
    );

    // The (386) push lands mid-session: the group gains the stranger with the
    // manage power 2302-2303 reads.
    move_group_push(
        &frame,
        stranger,
        BTreeMap::from([(group_uuid(), OBJECT_MANIPULATE)]),
    );

    move_drag(&frame, stranger, circuit_uuid(), row, folder_uuid());
    let jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "a grant after login must admit the stranger's drag: the pin consults \
         the group service at 2299-2300, and Ferroan read the viewer's frozen \
         login rights, which a mid-session grant does not touch"
    );
}

/// The mirror: a revocation after login refuses again, because the push replaces
/// the whole entry and the gate reads it at check time. The prerequisite
/// assertion is part of the witness — on the code before the finding the grant
/// itself admitted nothing, and a refusal that was always there would pass
/// vacuously.
///
/// Red on the code before the finding: the grant admits the stranger's drag, as
/// the case above requires.
#[test]
fn a_group_revocation_after_login_refuses_again() {
    let frame = move_frame(
        vec![move_row(MOVE_ROW_A, "card", group_uuid(), LOCKED, LOCKED)],
        group_uuid(),
        group_uuid(),
        false,
    );
    let stranger = stranger_uuid();
    move_viewer(&frame, stranger, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();

    move_group_push(
        &frame,
        stranger,
        BTreeMap::from([(group_uuid(), OBJECT_MANIPULATE)]),
    );
    move_drag(&frame, stranger, circuit_uuid(), row, folder_uuid());
    let jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "the grant admits the stranger's drag, as the case above requires"
    );

    // The revocation: the push replaces the entry whole with no membership for
    // the group, as the pin's cache `Put` does when the service answers less.
    move_group_push(&frame, stranger, BTreeMap::new());

    move_drag(&frame, stranger, circuit_uuid(), row, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "a revocation after login must refuse the stranger's drag again: the \
         pin reads the service at check time, and Ferroan's frozen login rights \
         would have kept the grant"
    );
}

// ── The serialization queue: one move out at a time per seated circuit ──────

/// `MoveTaskInventory` (288) is registered on the circuit's own `JobEngine`
/// (`LLClientView.cs` 8613, `JobEngine.cs` 75, concurrency one), so the pin runs
/// one drag's handler to `RemoveNonCopyTaskItemFromPrim`'s removal at
/// `Scene.Inventory.cs` 2069 **before** the next queued packet's handler looks the
/// row up at 2098. Two drags out of one prim by one viewer therefore cannot build
/// two items from one non-copy row: the first's removal has already run, and 2098
/// finds the row gone. Ferroan posts the job to the region's worker (D39: the
/// frame thread does no I/O) and the removal lands on a later frame turn, so a
/// second drag admitted while the first is out would build a second item from a
/// row the first has not yet taken — the finding the review marked FIX. The frame
/// now defers that drag behind the move in flight and re-runs it when the
/// completion drains it, against the row as the completion left it.
///
/// Red on the code before the finding: the second drag admitted a second job while
/// the first was still out, and the completion then removed the one row out from
/// under both, leaving the mover two items from one non-copy row.
#[test]
fn a_second_drag_while_the_first_is_out_does_not_build_a_second_item() {
    let frame = move_frame(
        vec![move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED)],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();

    // The first drag admits and posts one job. The row carries no Copy, so the
    // completion's 2034-2036 test will take it out of the part.
    move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let first = jobs.remove(0);

    // The second drag arrives while the first is still out: no completion has run,
    // so the row is still in the part. The pin's serialized circuit would find the
    // row gone at 2098 and build nothing; Ferroan defers the drag instead of
    // admitting a second job from the row the first has not taken.
    move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the second drag must queue behind the first: the pin's circuit runs 2098's \
         lookup only after 2069's removal, and Ferroan admitted a second job while \
         the first was still out"
    );

    // The first move's completion runs: the row is non-copy, so 2069 takes it out
    // of the part, and the drain re-runs the deferred drag against the row as the
    // completion left it — gone — so 2098-2106 answers in silence and no second
    // job is built, exactly as the pin's serialized 2098 lookup would.
    move_complete(&frame, first);
    assert!(
        move_stored_row(&frame, row).is_none(),
        "the non-copy row leaves the part at the completion (2069)"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the deferred drag re-ran against the gone row and built nothing: the pin's \
         serialized 2098 lookup finds the row gone"
    );
}

/// The bound `docs/limits/region.task-move-queued.md` makes with its row: one
/// seated circuit may stack at most [`TASK_MOVE_ROW_QUEUED`] drags behind the one
/// move in flight,
/// and a drag past that is refused in silence — it posts no job, builds no item and
/// the viewer hears nothing, the same answer a refused gate gives — and reports.
/// The pin has no Ferroan-style queue to bound: its queue is the circuit's packet
/// buffer, bounded by the transport and by the viewer's own rate. Every number
/// here is the row's own and not the constant's — see [`TASK_MOVE_ROW_QUEUED`] for
/// why, and for the mutation the distinction catches. The lock is the
/// counter-reading cases' own (`crate::parcels::limits_lock`).
#[test]
fn a_full_task_move_queue_refuses_and_reports_the_bound() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::frame::TASK_MOVE_QUEUED,
        TASK_MOVE_ROW_QUEUED,
        "the bound moved off the number `docs/limits/region.task-move-queued.md` \
         documents"
    );
    let frame = move_frame(
        vec![move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED)],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();
    let before = crate::parcels::limit_hits(ferroan_diag::REGION_TASK_MOVE_QUEUED, "refuse");

    // The first drag is in flight: it holds the queue's one place and posts the
    // one job. No completion runs, so it stays in flight for the rest of the case.
    move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());

    // [`TASK_MOVE_ROW_QUEUED`] more drags stack behind it, each deferred in arrival
    // order, and a queue that is not yet full must not report the bound.
    for _ in 0..TASK_MOVE_ROW_QUEUED {
        move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());
    }
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::REGION_TASK_MOVE_QUEUED, "refuse"),
        before,
        "a queue that is not yet full must not report the bound"
    );

    // The seventeenth queued drag crosses the bound: refused in silence, and the id
    // moves by one carrying the configured and observed values its row documents.
    move_drag(&frame, mover, circuit_uuid(), row, folder_uuid());
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::REGION_TASK_MOVE_QUEUED, "refuse"),
        before + 1,
        "the full queue did not report the bound"
    );
    // The readout's own line: the bound its row documents and the value that
    // crossed it. Only this case reports the id in the binary, so the line the
    // ring keeps is this one.
    let reported = format!(
        "limit {} hard refuse configured={} observed={} route=task-move-queued",
        ferroan_diag::REGION_TASK_MOVE_QUEUED,
        TASK_MOVE_ROW_QUEUED,
        TASK_MOVE_ROW_QUEUED + 1,
    );
    let rendered = ferroan_diag::render();
    assert!(
        rendered.contains(&reported),
        "the readout does not carry the documented bound; looking for\n{reported}\nin\n{rendered}"
    );

    // The inbox read last, and it has to: only the in-flight drag posted, the
    // [`TASK_MOVE_ROW_QUEUED`] behind it and the refused seventeenth posted nothing.
    let mut queued = 0;
    while inbox.try_recv().is_ok() {
        queued += 1;
    }
    assert_eq!(
        queued, 1,
        "only the in-flight drag posted a job; the queue holds the rest"
    );
}

// ── The circuit's closure: a waiting drag does not survive its viewer ───────

/// The independent review's FIX (`codex-review-auto-20261230-2000.md`): a
/// waiting drag survives the closure of its viewer circuit. The serialization
/// fix above keeps waiting drags by agent id, so when the viewer leaves with a
/// drag still queued, that drag stays queued — and the in-flight move's
/// completion then submits it, posting a job for a viewer the region has
/// already forgotten. The pin has no such job: closing the circuit stops its
/// packet processor (`LLClientView.cs` 637), which clears the running flag,
/// disposes the waiting queue and ends the processing loop after the current
/// handler returns (`JobEngine.cs` 107, 123, 221). The waiting drag is
/// discarded with the circuit; only the move already in flight is left to
/// finish.
///
/// Red on the code before the fix, over two **distinct** non-copy rows as the
/// review checked it: the first drag's job is held, the second drag queues, the
/// viewer is removed and the first job's completion runs. The first source row
/// leaves the part as expected, but the drain re-runs the second drag against
/// its own row — still in the part, because it is a second row and not the one
/// the first job took — and posts a job for the departed viewer. A single row
/// would hide it: the re-run would find its own row gone at 2098 and post
/// nothing, so the case that witnesses the fix needs the second row to survive
/// the first move.
#[test]
fn a_departure_discards_the_waiting_drag_and_the_completion_builds_nothing() {
    let frame = move_frame(
        vec![
            move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_B, "scroll", owner_uuid(), LOCKED, LOCKED),
        ],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row_a = row_uuid();
    let row_b = Uuid::from_u128(MOVE_ROW_B);

    // The first drag admits and posts one job. The row carries no Copy, so the
    // completion's 2034-2036 test will take it out of the part.
    move_drag(&frame, mover, circuit_uuid(), row_a, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let first = jobs.remove(0);

    // The second drag arrives while the first is still out and queues behind it,
    // against its own distinct row — the row the review's case needed for the
    // drain to have something to re-run.
    move_drag(&frame, mover, circuit_uuid(), row_b, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the second drag queues behind the first: the pin's circuit runs 2098's \
         lookup only after 2069's removal"
    );

    // The viewer leaves. Pin10 stops the circuit's packet processor here
    // (`LLClientView.cs` 637 → `JobEngine.cs` 107/123/221): the running flag
    // clears, the waiting queue is disposed and the loop ends after the current
    // handler returns, so the second drag is discarded and the in-flight move is
    // left to finish.
    frame
        .remove(mover)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the departure answers");

    // The first move's completion runs. The in-flight move still finishes, so
    // row A leaves the part at 2069; but the waiting drag belonged to the
    // departed circuit and was discarded with it, so the drain builds nothing
    // for the viewer that is gone.
    move_complete(&frame, first);
    assert!(
        move_stored_row(&frame, row_a).is_none(),
        "the in-flight move still finishes: the non-copy row leaves the part (2069)"
    );
    assert!(
        move_stored_row(&frame, row_b).is_some(),
        "the discarded drag never ran: row B stays in the part"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the completion must not submit a job for the departed viewer: Pin10 \
         discards the waiting drag when the circuit closes (`JobEngine.cs` 123), \
         where the pre-fix drain re-ran it against row B and posted a job"
    );
}

/// The independent review's FIX (`codex-review-auto-20261230-2150.md`), and the
/// case Q915's design, point 3, decides at the seat rather than at the drain: a
/// queued drag must not run when a replacement view child takes the departed
/// circuit's seat first. The region seats the replacement during admission
/// (`simulation.rs` 2149) and the frame records the new owner at the `ViewChild`
/// arm, but the old circuit's owner-checked removal then returns early and never
/// reaches the drop beside it. Under this design the queue leaves at the seat
/// change: the arm that writes the new owner drops any queue whose generation is
/// not the one being seated, so the departed circuit's waiting drag is gone before
/// the replacement could be given it. The drain's generation gate is the second
/// lock on the same thing — a completion of the departed circuit's move finds no
/// queue of its own to re-run. The pin has no such job: it stops the old circuit's
/// processor (`LLClientView.cs` 637) and disposes that circuit's waiting queue
/// (`JobEngine.cs` 123).
///
/// This is the replacement ordering the region already exercises at
/// `a_replaced_root_does_not_remove_the_view_child` (`main.rs` 21516), driven here
/// at the frame's own door. Red on the code before either tie — the per-drag one
/// this replaces, and the seat-derived one before it — over two distinct non-copy
/// rows as the review checked it: the first drag's job is held, the second queues,
/// a view child is seated under a different generation, the old circuit's cleanup
/// is refused by the owner check, and the first job's completion runs. The first
/// row leaves the part, but the drain re-runs the second drag against its own row
/// and posts a job the replaced circuit must not be given.
#[test]
fn a_replacement_seat_discards_the_departed_circuits_waiting_drag() {
    let frame = move_frame(
        vec![
            move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_B, "scroll", owner_uuid(), LOCKED, LOCKED),
        ],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row_a = row_uuid();
    let row_b = Uuid::from_u128(MOVE_ROW_B);

    // The first drag admits and posts one job; the row carries no Copy, so the
    // completion's 2034-2036 test will take it out of the part.
    move_drag(&frame, mover, circuit_uuid(), row_a, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let first = jobs.remove(0);

    // The second drag arrives while the first is still out and queues behind it,
    // against its own distinct row — the row the review's case needed for the
    // drain to have something to re-run.
    move_drag(&frame, mover, circuit_uuid(), row_b, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the second drag queues behind the first: the pin's circuit runs 2098's \
         lookup only after 2069's removal"
    );

    // A replacement view child takes the seat under a different generation: the
    // region seats it during admission and the frame records the new owner at the
    // `ViewChild` arm, which drops the departing circuit's queue at the moment the
    // seat changes (Q915's design, point 3). The replacement admits no move of its
    // own, so it opens no queue.
    frame
        .seat_view_child(mover, pose_at([132.0, 64.0, 25.0]), replacement_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the view child seats");

    // The old circuit's cleanup runs, but the owner check refuses it: the seat now
    // belongs to the replacement, so the removal returns before it can touch the
    // seat or anything beside it. The waiting drags are already gone — the seat
    // change took them — and the pin disposes the closed circuit's waiting queue
    // here as well (`LLClientView.cs` 637 → `JobEngine.cs` 123).
    let leaving = frame
        .remove_owned(mover, circuit_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the cleanup answers");
    assert!(
        leaving.is_none(),
        "the old owner's cleanup must be refused: the replacement took the seat"
    );

    // The first move's completion runs. The in-flight move still finishes, so
    // row A leaves the part at 2069; but the waiting drag belonged to the
    // departed circuit, so the drain — now tied to the seat's owner — leaves it
    // behind and builds nothing for the replaced circuit.
    move_complete(&frame, first);
    assert!(
        move_stored_row(&frame, row_a).is_none(),
        "the in-flight move still finishes: the non-copy row leaves the part (2069)"
    );
    assert!(
        move_stored_row(&frame, row_b).is_some(),
        "the discarded drag never ran: row B stays in the part"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the completion must not submit a job for the replaced circuit: the seat's \
         owner changed, and Pin10 disposes the closed circuit's waiting queue \
         (`JobEngine.cs` 123), where the pre-fix drain re-ran the drag against \
         row B and posted a job"
    );
}

/// Q915's design, point 2, and the review's FIX A
/// (`codex-review-auto-20261231-0019.md`): "a full queue from the departed
/// circuit drops the replacement's first drag." The bound of 16 is **per circuit
/// generation**, and a generation that has been replaced has no queue at all — the
/// seat change drops the departed circuit's waiting drags at the moment it happens
/// (`frame.rs`'s `Request::Pose` and `Request::ViewChild` arms, the case below for
/// the first of the two) — so the replacement starts from an
/// empty queue and its first drag is admitted while the departed circuit's move is
/// still out. Counting the bound over the agent's drags instead, which is the shape
/// before this design: admission counted all 16 pending entries and the departed
/// circuit's were discarded only when its in-flight move completed, so the
/// replacement's first drag met a full queue it never filled and was refused in
/// silence, and the viewer's replacement got nothing out of a prim the first
/// circuit's move had already left.
///
/// Red on the code before the fix: the departing circuit fills its queue to the
/// bound on a second row before the replacement seats, and the replacement's drag
/// on that row then posts no job — the inbox comes back empty and the
/// "admitted at once" assertion below fails. Both rows are non-copy and distinct,
/// as the review's cases are, so the departed circuit's completion has a row of its
/// own to take and the replacement's row survives to be read back.
#[test]
fn a_full_queue_of_the_departed_circuit_does_not_drop_the_replacements_first_drag() {
    // Filling a queue to the bound means a drag that meets it reports
    // `region.task-move-queued` into the one global counter
    // `a_full_task_move_queue_refuses_and_reports_the_bound` reads. That case holds
    // `limits_lock` for its own reading and this holds it for the same reason: the
    // two cannot run at once and leave a hit inside the other's window.
    let _limits = crate::parcels::limits_lock();
    let frame = move_frame(
        vec![
            move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_B, "scroll", owner_uuid(), LOCKED, LOCKED),
        ],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row_a = row_uuid();
    let row_b = Uuid::from_u128(MOVE_ROW_B);

    // The departing circuit's first drag admits and posts one job; the row carries
    // no Copy, so its completion's 2034-2036 test takes row A out of the part.
    move_drag(&frame, mover, circuit_uuid(), row_a, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let first = jobs.remove(0);

    // The departing circuit then fills its own queue to the bound, on a second row,
    // and nothing posts: the pin's serialized circuit runs 2098's lookup only after
    // 2069's removal, so these sixteen wait on the move in flight.
    for _ in 0..TASK_MOVE_ROW_QUEUED {
        move_drag(&frame, mover, circuit_uuid(), row_b, folder_uuid());
    }
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departing circuit's queue holds the drags behind its move in flight, \
         and the bound has not been crossed yet"
    );

    // A replacement view child takes the seat: the region seats it during admission
    // (`simulation.rs` 2149) and the frame records the new owner at the
    // `ViewChild` arm, which drops the departed circuit's queue with it — the pin
    // disposes the closed circuit's own waiting queue (`JobEngine.cs` 123) when its
    // processor stops (`LLClientView.cs` 637).
    frame
        .seat_view_child(mover, pose_at([132.0, 64.0, 25.0]), replacement_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the view child seats");

    // The old circuit's cleanup runs, but the owner check refuses it: the seat now
    // belongs to the replacement, so the departing circuit cannot take its queue
    // with it through the removal either.
    let leaving = frame
        .remove_owned(mover, circuit_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the cleanup answers");
    assert!(
        leaving.is_none(),
        "the old circuit's cleanup must be refused: the replacement took the seat"
    );

    // The replacement's first drag is admitted at once. Its queue is its own and
    // empty, so the departed circuit's full one stands between it and the bound not
    // at all: the pin gives every circuit its own `JobEngine` (`LLClientView.cs`
    // 555), and the disposal at `JobEngine.cs` 123 takes the closed circuit's own
    // waiting queue with it and no other's.
    move_drag(&frame, mover, replacement_uuid(), row_b, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "the replacement's first drag must be admitted: the departed circuit's full \
         queue is not its own, and a bound counted over the agent's drags refused \
         this drag in silence"
    );
    assert_eq!(
        move_job(jobs.remove(0)).item_id,
        row_b,
        "the admitted job is the replacement's drag, for row B"
    );

    // The departing circuit's move completes. Its in-flight removal still finishes,
    // as the pin's running handler does, so row A leaves the part at 2069; the
    // drain looks at that circuit's queue and finds none, so the sixteen drags it
    // was holding left with the seat and post nothing. Row B stays in the part
    // because the replacement's job has not completed.
    move_complete(&frame, first);
    assert!(
        move_stored_row(&frame, row_a).is_none(),
        "the in-flight move still finishes: the non-copy row leaves the part (2069)"
    );
    assert!(
        move_stored_row(&frame, row_b).is_some(),
        "the replacement's drag built an item but its job has not completed: row B \
         stays in the part"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departed circuit's waiting drags left with the seat and must not \
         re-run: a completion of its move looks only at its own generation's queue"
    );
}

/// Q915's design, point 3, at the door the region reaches **first**. Every
/// admission posts the chat pose before it seats a view child
/// (`circuit_dispatch.rs` 1218-1237: `attach_chat` at 1218, `seat_view_child` at
/// 1231 and only `if view_child`), so for a replacement circuit the frame's
/// `Request::Pose` arm is the first seat change to run, the `Request::ViewChild`
/// arm behind it is the second, and where `view_child` is false the first is the
/// only one that runs at all. The drop is therefore in both arms, and this is the
/// case for the one the other cannot stand in for.
///
/// Red on the code without the drop in the `Pose` arm: the departing circuit fills
/// its queue to the bound on a second row, the replacement's login pose seats under
/// a new generation and leaves that queue standing, and the replacement's first
/// drag meets a bound it never filled and is refused in silence — the inbox comes
/// back empty at the "admitted at once" assertion below. The pin has no such drag
/// to lose: the closed circuit's own engine ends (`LLClientView.cs` 637 →
/// `JobEngine.cs` 221) and its waiting queue is disposed with it (123), so the
/// replacement's circuit starts from an empty one of its own.
#[test]
fn a_replacement_login_pose_drops_the_departed_circuits_waiting_drag() {
    // As in [`a_full_queue_of_the_departed_circuit_does_not_drop_the_replacements_first_drag`]:
    // the departed circuit's queue is filled to the bound, and a drag that met it
    // would report into the counter the bound case reads.
    let _limits = crate::parcels::limits_lock();
    let frame = move_frame(
        vec![
            move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_B, "scroll", owner_uuid(), LOCKED, LOCKED),
        ],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row_a = row_uuid();
    let row_b = Uuid::from_u128(MOVE_ROW_B);

    // The departing circuit's first drag admits and posts one job, and it then
    // fills its own queue to the bound on a second row: the pin's serialized
    // circuit runs 2098's lookup only after 2069's removal, so these wait.
    move_drag(&frame, mover, circuit_uuid(), row_a, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let first = jobs.remove(0);
    for _ in 0..TASK_MOVE_ROW_QUEUED {
        move_drag(&frame, mover, circuit_uuid(), row_b, folder_uuid());
    }
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departing circuit's queue holds the drags behind its move in flight"
    );

    // A replacement circuit's `UseCircuitCode` posts its chat pose, which is the
    // region's first seat change (`circuit_dispatch.rs` 1218): the frame's `Pose`
    // arm re-seats the agent under the new generation and drops the departing
    // circuit's queue with it. This is the seated presence a root, not a child
    // seated by its own generation, so the keep-branch above the arm does not
    // answer here and the arm re-seats.
    frame
        .post_login(mover, pose_at([132.0, 64.0, 25.0]), replacement_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the login pose seats");

    // The replacement's first drag is admitted at once: its queue is its own and
    // empty, so the departed circuit's full one stands between it and the bound not
    // at all.
    move_drag(&frame, mover, replacement_uuid(), row_b, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "the replacement's first drag must be admitted: the departed circuit's full \
         queue left with its seat at the login pose, and a queue left standing \
         refused this drag in silence"
    );
    assert_eq!(
        move_job(jobs.remove(0)).item_id,
        row_b,
        "the admitted job is the replacement's drag, for row B"
    );

    // The departing circuit's move completes. Its in-flight removal still finishes,
    // as the pin's running handler does, so row A leaves the part at 2069; the
    // drain looks at that circuit's generation and finds no queue of its own, so
    // the sixteen drags it was holding post nothing.
    move_complete(&frame, first);
    assert!(
        move_stored_row(&frame, row_a).is_none(),
        "the in-flight move still finishes: the non-copy row leaves the part (2069)"
    );
    assert!(
        move_stored_row(&frame, row_b).is_some(),
        "the replacement's drag built an item but its job has not completed: row B \
         stays in the part"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departed circuit's waiting drags left with its seat and must not re-run"
    );
}

/// Q915's design, points 1 and 3, and the review's FIX B
/// (`codex-review-auto-20261231-0019.md`): "a late drag from the departing circuit
/// can be attributed to the replacement." The circuit's identity never reached the
/// frame before this design — the post carried the packet's three fields and
/// nothing else, so the frame derived the owning circuit from the seat it had
/// *now*, and a drag the departed circuit posted after the seat changed was
/// recorded under the replacement and re-run by the replacement's drain. Admission
/// signals the departing circuit to stop (`simulation.rs` 1256) and seats the
/// replacement at 2149 without waiting for the old receive loop, which can still
/// handle one buffered datagram before it polls the stop again. The pin has no such
/// drag: the closed circuit's engine has ended its processing loop
/// (`JobEngine.cs` 221), so its handler never runs at all.
///
/// The drag is therefore refused at admission, against the generation the receiving
/// circuit stamped into the post, and the frame never derives a circuit from the
/// seat. Red on the code before the fix twice over: the late drag is deferred under
/// the replacement's seat and the departed circuit's completion re-runs it against
/// row B and posts a job, and — with the drop at the seat change already in place —
/// it is admitted at once and posts a job before any completion runs. Either way
/// the "builds nothing" assertion below fails and row B leaves the object under a
/// move the replacement's viewer never asked for.
#[test]
fn a_drag_of_the_departed_generation_is_refused_after_the_seat_changes() {
    let frame = move_frame(
        vec![
            move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_B, "scroll", owner_uuid(), LOCKED, LOCKED),
        ],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row_a = row_uuid();
    let row_b = Uuid::from_u128(MOVE_ROW_B);

    // The seated circuit's first drag admits and posts one job, and the row it
    // names is non-copy, so its completion takes row A out of the part.
    move_drag(&frame, mover, circuit_uuid(), row_a, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let first = jobs.remove(0);

    // A replacement view child takes the seat while that move is still out.
    frame
        .seat_view_child(mover, pose_at([132.0, 64.0, 25.0]), replacement_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the view child seats");

    // A late drag of the departed circuit arrives, buffered before its receive loop
    // polled the stop, and carries the generation it was admitted with rather than
    // the seat's. It is refused at admission: no job, no item, and nothing to tell
    // the viewer, as the pin's stopped engine has nothing to run.
    move_drag(&frame, mover, circuit_uuid(), row_b, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departed circuit's late drag is refused at admission and posts no job"
    );
    assert!(
        move_stored_row(&frame, row_b).is_some(),
        "the non-copy row the late drag named stays in the object: nothing was \
         built from it"
    );

    // The departed circuit's move completes. Its in-flight removal still finishes,
    // as the pin's running handler does, so row A leaves the part at 2069; the
    // drain looks at that circuit's queue and finds none.
    move_complete(&frame, first);
    assert!(
        move_stored_row(&frame, row_a).is_none(),
        "the in-flight move still finishes: the non-copy row leaves the part (2069)"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departed circuit's completion must build nothing for the replacement: \
         before this design the frame read the owning circuit off the seat, so the \
         late drag was recorded under the replacement and the drain re-ran it here"
    );
    assert!(
        move_stored_row(&frame, row_b).is_some(),
        "the non-copy row stays in the object: the drag that named it was refused, \
         so no completion of any move removes it"
    );

    // The seated circuit's own drag on the same row is admitted, which is what
    // makes the refusal above the circuit's and not the row's.
    move_drag(&frame, mover, replacement_uuid(), row_b, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "the seated circuit's own drag on the same row is admitted"
    );
    assert_eq!(
        move_job(jobs.remove(0)).item_id,
        row_b,
        "the admitted job is the seated circuit's drag, for row B"
    );
}

/// Q915's design, point 4: "a move already in flight finishes, as the pin's
/// running handler does; its completion looks only at its own generation's queue."
/// The drain's generation gate is the second lock on that and it is reachable — a
/// seat change drops the departed circuit's queue and does not recall its move, so
/// the seated circuit can open a queue of its own and then have the departed
/// circuit's completion arrive against it.
///
/// Without the gate the stale completion pops the seated circuit's deferred drag
/// and the admission check below refuses it, because the drag carries the seated
/// circuit's generation and the check compares against the seat: the drag is
/// dropped rather than left waiting, and the seated circuit's own completion then
/// finds an empty queue. The viewer loses a drag to a circuit that is gone. The
/// gate keeps it, and the seated circuit's own completion re-runs it.
///
/// The pin gives every circuit its own `JobEngine` (`LLClientView.cs` 555) and
/// disposes only the closed circuit's own waiting queue (`JobEngine.cs` 123), so
/// the seated circuit's drag waits on its own move's completion and no other's.
///
/// Red on the code without the gate: the departed circuit's completion drains the
/// seated circuit's queue, the deferred drag is refused at admission and lost, and
/// the seated circuit's completion posts nothing — the "re-runs its own deferred
/// drag" assertion below fails on an empty inbox.
#[test]
fn a_departed_circuits_completion_does_not_drain_the_seated_circuits_queue() {
    let frame = move_frame(
        vec![
            move_row(MOVE_ROW_A, "card", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_B, "scroll", owner_uuid(), LOCKED, LOCKED),
            move_row(MOVE_ROW_C, "note", owner_uuid(), LOCKED, LOCKED),
        ],
        owner_uuid(),
        Uuid::nil(),
        true,
    );
    let mover = owner_uuid();
    move_viewer(&frame, mover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row_a = row_uuid();
    let row_b = Uuid::from_u128(MOVE_ROW_B);
    let row_c = Uuid::from_u128(MOVE_ROW_C);

    // The first circuit's drag admits and posts one job on row A, and the row is
    // non-copy, so its completion takes row A out of the part.
    move_drag(&frame, mover, circuit_uuid(), row_a, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "the first drag admits one job");
    let departed = jobs.remove(0);

    // A replacement takes the seat, which drops that circuit's queue. Its own drag
    // then opens a queue of its own on row B, and a second drag defers behind it on
    // a third row — the pin's serialized circuit runs 2098's lookup only after
    // 2069's removal, so this one waits on its own circuit's move.
    frame
        .seat_view_child(mover, pose_at([132.0, 64.0, 25.0]), replacement_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the view child seats");
    move_drag(&frame, mover, replacement_uuid(), row_b, folder_uuid());
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "the seated circuit's drag admits while the departed circuit's move is \
         still out: its queue is its own"
    );
    let seated = jobs.remove(0);
    move_drag(&frame, mover, replacement_uuid(), row_c, folder_uuid());
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the seated circuit's second drag defers behind its own move in flight"
    );

    // The departed circuit's move completes. A seat change does not recall it, so
    // it is still out; its removal is gated by no generation, so row A leaves the
    // part at 2069, and its drain looks at its own generation's queue and finds
    // none — the queue standing is the seated circuit's.
    move_complete(&frame, departed);
    assert!(
        move_stored_row(&frame, row_a).is_none(),
        "the in-flight move still finishes: the non-copy row leaves the part (2069)"
    );
    assert!(
        move_jobs(&mut inbox).is_empty(),
        "the departed circuit's completion must not drain the seated circuit's \
         queue: it looks only at its own generation's"
    );
    assert!(
        move_stored_row(&frame, row_c).is_some(),
        "the seated circuit's deferred drag is still waiting on its own move"
    );

    // The seated circuit's own completion finishes its move — row B leaves the part
    // at 2069 — and then re-runs its own deferred drag, which finds row C where it
    // was and admits against it.
    move_complete(&frame, seated);
    assert!(
        move_stored_row(&frame, row_b).is_none(),
        "the seated circuit's in-flight move still finishes: row B leaves (2069)"
    );
    let mut jobs = move_jobs(&mut inbox);
    assert_eq!(
        jobs.len(),
        1,
        "the seated circuit's own completion re-runs its own deferred drag: a \
         completion of another circuit's move must not take the drag with it"
    );
    assert_eq!(
        move_job(jobs.remove(0)).item_id,
        row_c,
        "the re-run job is the seated circuit's deferred drag, for row C"
    );
}
