// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `attach`: the attachment module over the wire on both servers, Q571g
//! (row P2.13g).
//!
//! One account rezzes two boxes, takes a copy of each into Objects, drives the
//! module's six client packets in an order the pin's handlers accept, and takes
//! the two boxes away again: `RezSingleAttachmentFromInv` (395),
//! `ObjectDetach` (113), `RezMultipleAttachmentsFromInv` (396),
//! `DetachAttachmentIntoInv` (397), `ObjectDrop` (114) and `ObjectAttach`
//! (112). It logs out while one attachment is worn and logs in again, so the
//! second arrival walk runs `AttachmentsModule.RezAttachments`
//! (`AttachmentsModule.cs` 399) over the appearance row the first walk wrote,
//! and finds exactly one object. That second arrival is what "logs in wearing
//! attachments" means on the wire.
//!
//! The order is the pin's, not an arbitrary one:
//!
//! * 112 calls `CanTakeObject` (`AttachmentsModule.cs` 1479), and the pin's
//!   handler answers false for an object that is already an attachment
//!   (`PermissionsModule.cs` 1973–1975, the comment "take is not a attachment
//!   op" over `if(sog.IsAttachment) return false`). The 112 therefore needs an
//!   object on the ground, and only 114 puts a worn object back there: 113 and
//!   397 both end in `DetachSingleAttachmentToInv` (916), which deletes the
//!   group (945, under the zero `FromItemID` test at 932) or takes it out of
//!   the scene and rewrites its item (970 and 975, a non-zero one), and never
//!   rezzes it.
//! * 114 (`DetachSingleAttachmentToGround`) returns without a word for a temp
//!   attachment (`AttachmentsModule.cs` 844–846, "As per Linden spec, drop is
//!   disabled for temp attachs"), so the object it drops must carry a
//!   `FromItemID`. A rez from inventory sets one
//!   (`InventoryAccessModule.cs` 1307, `if (isAttachment) so.FromItemID =
//!   item.ID`, inside `DoPreRezWhenFromItem` at 1154, called from `RezObject`
//!   at 1035), which is what the 395 and the 396 ask for.
//! * 113 and 397 take the branch that returns the item to inventory only with a
//!   non-zero `FromItemID` (970 and 975), for that reason.
//!
//! An `AgentAlertMessage` is the only packet the pin sends for a refusal it
//! reports at all, so every step fails the run on one. The refusals it does
//! not report are silent, and a step that met one shows up as a missing object
//! update rather than as an error here; the harness's capture compare is what
//! notices.
//!
//! On a failure in the middle the run puts what it made away before it reports
//! it: every attachment it knows about is detached to the inventory, every prim
//! it rezzed is taken off the ground, and the account logs out. The list
//! belongs to the caller, and the two walks that watch the region take it as a
//! parameter and note into it each object they scan rather than handing a list
//! back at the end: an object the region reported is in it whether the step it
//! arrived with went on, came up short of its count, or was refused, because a
//! `?` at a call site discards an `Err` and everything the walk had seen along
//! with it. The list carries the circuit it was made on and is emptied and
//! re-keyed when the run logs in again, because the second circuit hands out
//! local ids of its own and a number from the first can name an object this run
//! never touched; `put_away` refuses a list that is not the open session's
//! rather than retiring that object with it. The line the run reports carries
//! what the cleanup did — the handles it sent and the ones whose send failed —
//! and not an `ok`, because whether the region obeyed a detach is something only
//! the capture compare can see.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use glam::{Quat, Vec3};
use uuid::Uuid;

use super::{Harness, enter, fetch_folder, leave};
use crate::login::LoginResponse;
use crate::session::{Agent, Session};
use crate::world::{self, SeenObject};
use ferroan_protocol::Msg;
use ferroan_protocol::msgs::{
    DetachAttachmentIntoInv, ObjectAttach, ObjectDetach, ObjectDrop, RezMultipleAttachmentsFromInv,
    RezSingleAttachmentFromInv, object_attach, object_detach, object_drop,
    rez_multiple_attachments_from_inv,
};

/// `AttachmentPoint.Chest`, the pin's enum value 1.
const CHEST: u8 = 1;
/// `AttachmentPoint.LeftHand`, the pin's enum value 5 and its fallback (666).
const LEFT_HAND: u8 = 5;
/// `AttachmentPoint.RightHand`, the pin's enum value 6.
const RIGHT_HAND: u8 = 6;

/// How long one step waits for the region.
const WAIT: Duration = Duration::from_secs(20);
/// How long a step stays quiet before it counts as finished.
const QUIET: Duration = Duration::from_millis(800);
/// The polling gap between two inventory folder fetches.
const POLL: Duration = Duration::from_millis(500);
/// How long the run leaves the session alone so the queued appearance save
/// (`AvatarFactory.QueueAppearanceSave`) reaches the avatar service before the
/// logout, which is what the second arrival reads.
const SAVE: Duration = Duration::from_secs(6);

/// Where the two boxes go, apart so no position names two of them.
const FIRST_AT: Vec3 = Vec3::new(126.0, 128.0, 22.0);
const SECOND_AT: Vec3 = Vec3::new(130.0, 128.0, 22.0);
const BOX_SCALE: Vec3 = Vec3::new(0.3, 0.3, 0.3);

/// Every prim this session has reported, as a `(full id, local id)` pair. A
/// pair rather than a full id, because rezzing an item again gives the object
/// the item's asset carries: the same uuid under a new local id.
type Known = BTreeSet<(Uuid, u32)>;

/// What one scan of the inbox found.
struct Scan {
    prims: Vec<SeenObject>,
    alert: Option<String>,
}

/// What the run made, so a failure in the middle can put it away.
///
/// A local id is the region's, and each circuit hands out its own: the same
/// number on two sessions can name two different objects, and on a session that
/// has closed it can name an object this run never touched. [`Made::owner`] is
/// the agent data of the circuit that handed these ids out, so [`put_away`] can
/// refuse a list that does not belong to the session it is given instead of
/// retiring an unrelated object with it.
#[derive(Default)]
struct Made {
    /// The circuit these ids came from, once one has been claimed.
    owner: Option<Agent>,
    /// Every prim local id this run reported.
    prims: Vec<u32>,
    /// The ones worn when the run stopped.
    worn: Vec<u32>,
}

impl Made {
    /// A list belonging to `agent`'s circuit and holding nothing yet. The only
    /// way to give a list an owner, and it empties the old one with it: after a
    /// re-login the caller has no business carrying the first circuit's numbers
    /// across, so the swap has to be an emptying and a re-keying in one step.
    fn for_session(agent: Agent) -> Made {
        Made {
            owner: Some(agent),
            ..Made::default()
        }
    }

    /// Whether these ids are the ones `agent`'s circuit handed out. False for a
    /// list that never claimed a circuit, and false for one made on a circuit
    /// that has closed.
    fn owned_by(&self, agent: Agent) -> bool {
        self.owner == Some(agent)
    }

    /// Notes prims as made on the ground, to be deleted. Idempotent, and it has
    /// to be: [`note_scan`] notes what a walk scanned and the step that called
    /// the walk notes what it asked for, and the same handle twice would send
    /// two deletes, the second of which the region refuses — so a cleanup that
    /// took everything away would report a refusal.
    fn note(&mut self, prims: &[SeenObject]) {
        for prim in prims {
            if !self.prims.contains(&prim.local_id) {
                self.prims.push(prim.local_id);
            }
        }
    }

    fn wear(&mut self, local_id: u32) {
        if !self.worn.contains(&local_id) {
            self.worn.push(local_id);
        }
    }

    fn unwear(&mut self, local_id: u32) {
        self.worn.retain(|known| *known != local_id);
    }
}

/// The account's Objects folder in the login skeleton.
fn objects_folder(login: &LoginResponse) -> Result<Uuid, String> {
    for folder in login.raw.get("inventory-skeleton").as_array() {
        let name = folder.get("name").as_str().trim_matches('"');
        let id = folder.get("folder_id").as_uuid();
        if name == "Objects" && !id.is_nil() {
            return Ok(id);
        }
    }
    Err("the login skeleton has no Objects folder".into())
}

/// The items in one folder, as `(name, item id)`, sorted.
async fn items(
    http: &reqwest::Client,
    session: &Session,
    folder: Uuid,
) -> Result<Vec<(String, Uuid)>, String> {
    let reply = fetch_folder(http, session, folder, session.agent().agent_id).await?;
    let mut out = Vec::new();
    for entry in reply.get("folders").as_array() {
        if entry.get("folder_id").as_uuid() != folder {
            continue;
        }
        for item in entry.get("items").as_array() {
            out.push((
                item.get("name").as_str().to_owned(),
                item.get("item_id").as_uuid(),
            ));
        }
    }
    out.sort();
    Ok(out)
}

fn scan(session: &mut Session, known: &mut Known) -> Scan {
    let mut found = Scan {
        prims: Vec::new(),
        alert: None,
    };
    while let Some(packet) = session.poll_inbox() {
        if found.alert.is_none() {
            found.alert = world::alert_text(&packet);
        }
        for object in world::objects_in(&packet) {
            if object.pcode == world::PCODE_PRIM && known.insert((object.full_id, object.local_id))
            {
                found.prims.push(object);
            }
        }
    }
    found
}

/// What a walk is waiting for, and so what each object it reports is.
///
/// A walk cannot tell the two apart by looking at them: a box rezzed on the
/// ground and an attachment rezzed onto the avatar both arrive as a prim object
/// update, and [`Scan`] carries no attached flag. The caller knows what it asked
/// the region for and says so, because [`put_away`] retires the two differently
/// and the pin answers each differently. `Client_OnObjectDetach`
/// (`AttachmentsModule.cs` 1505) looks the group up by local id and does not ask
/// whether it is an attachment, so a `113` reaches `DetachSingleAttachmentToInv`
/// (916) either way; there the first guard is `so.AttachedAvatar.NotEqual(sp.UUID)`
/// (918), which a group on the ground fails because its `AttachedAvatar` is the
/// zero id and not the agent's: `SceneObjectGroup.cs` 435–437 declares the
/// property under the remark "If we're not attached to an avatar then this is
/// UUID.Zero", and the one assignment in the pin that gives it an agent's id is
/// the attachment rez (`AttachmentsModule.cs` 1145). The pin logs a warning at
/// 920 and returns at 924 without touching it. Only the delete takes a ground box
/// away, and the detach is what ends an attachment: it clears the appearance row
/// (970) and rewrites the item (975).
#[derive(Clone, Copy)]
enum Wanted {
    /// An attachment the run's own rez asked for.
    Attachment,
    /// A prim on the ground the run's own rez asked for.
    Box,
}

/// Notes what one scan found, as the walk's caller knows it to be. Both walks
/// call it on every scan, before the alert is refused and before the count is
/// checked, so an object the region reported is in the put-away list whether or
/// not the step it arrived with went on; a drive that fails leaves the walk with
/// everything it had already scanned in the list.
fn note_scan(made: &mut Made, seen: &Scan, wanted: Wanted) {
    match wanted {
        Wanted::Attachment => {
            for prim in &seen.prims {
                made.wear(prim.local_id);
            }
        }
        Wanted::Box => made.note(&seen.prims),
    }
}

async fn drive(session: &mut Session) -> Result<(), String> {
    session
        .drive(super::STEP)
        .await
        .map_err(|error| error.to_string())
}

/// Drives one step until the traffic stops for `QUIET`, refusing an alert.
///
/// `made` is the caller's, and the walk notes into it as it scans rather than
/// handing its list back at the end: the `?` at a call site discards an `Err`,
/// and the objects a step saw before failing are exactly the ones the cleanup
/// has to retire. What it finds is noted as [`Wanted::Attachment`] and not as a
/// box, because a settle waits for nothing the run asked for: anything it sees is
/// a leftover or an unexpected extra, and the detach is the action the pin refuses
/// without touching an object that is not attached (918), where a delete would
/// destroy something this run did not make.
async fn settle(
    session: &mut Session,
    known: &mut Known,
    made: &mut Made,
) -> Result<Vec<SeenObject>, String> {
    let budget = Instant::now() + WAIT;
    let mut quiet = Instant::now();
    let mut prims = Vec::new();
    while Instant::now() < budget {
        drive(session).await?;
        let seen = scan(session, known);
        note_scan(made, &seen, Wanted::Attachment);
        if let Some(alert) = seen.alert {
            return Err(format!("the region refused a step with \"{alert}\""));
        }
        if seen.prims.is_empty() {
            if quiet.elapsed() >= QUIET {
                return Ok(prims);
            }
        } else {
            quiet = Instant::now();
            prims.extend(seen.prims);
        }
    }
    Err(format!(
        "the step never went quiet within {} seconds",
        WAIT.as_secs()
    ))
}

/// Drives until `count` new prims arrive, refusing an alert on the way, and
/// notes each one as `wanted` — what the caller asked the region for, since the
/// walk cannot read it off the update.
///
/// As with [`settle`], the walk notes into the caller's `made` as it scans. A
/// count that comes up short is the common case here: the 396 asks for two and
/// the region may report one and then fall silent, and that one is a worn
/// attachment the run has to take back off whether or not the step passed.
async fn wait_prims(
    session: &mut Session,
    known: &mut Known,
    made: &mut Made,
    wanted: Wanted,
    count: usize,
) -> Result<Vec<SeenObject>, String> {
    let budget = Instant::now() + WAIT;
    let mut prims = Vec::new();
    while prims.len() < count && Instant::now() < budget {
        drive(session).await?;
        let seen = scan(session, known);
        note_scan(made, &seen, wanted);
        if let Some(alert) = seen.alert {
            return Err(format!("the region refused a step with \"{alert}\""));
        }
        prims.extend(seen.prims);
    }
    if prims.len() < count {
        return Err(format!(
            "the region reported {} new prims, not {count}",
            prims.len()
        ));
    }
    Ok(prims)
}

async fn send<M: Msg>(session: &mut Session, message: &M) -> Result<(), String> {
    session
        .send(message, true)
        .await
        .map_err(|error| error.to_string())
}

fn attach(agent: Agent, point: u8, local_id: u32) -> ObjectAttach {
    let mut message = ObjectAttach::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.agent_data.attachment_point = point;
    message.object_data.push(object_attach::ObjectData {
        object_local_id: local_id,
        rotation: Quat::IDENTITY,
    });
    message
}

fn detach(agent: Agent, local_id: u32) -> ObjectDetach {
    let mut message = ObjectDetach::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data.push(object_detach::ObjectData {
        object_local_id: local_id,
    });
    message
}

fn to_ground(agent: Agent, local_id: u32) -> ObjectDrop {
    let mut message = ObjectDrop::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data.push(object_drop::ObjectData {
        object_local_id: local_id,
    });
    message
}

fn rez_item(agent: Agent, item: Uuid, point: u8) -> RezSingleAttachmentFromInv {
    let mut message = RezSingleAttachmentFromInv::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data.item_id = item;
    message.object_data.owner_id = agent.agent_id;
    message.object_data.attachment_pt = point;
    message
}

fn rez_items(agent: Agent, items: &[(Uuid, u8)]) -> RezMultipleAttachmentsFromInv {
    let mut message = RezMultipleAttachmentsFromInv::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    // The packet carries one to four ObjectData blocks.
    let count = items.len().min(4);
    message.header_data.total_objects = count as u8;
    for (item, point) in items.iter().take(count) {
        message
            .object_data
            .push(rez_multiple_attachments_from_inv::ObjectData {
                item_id: *item,
                owner_id: agent.agent_id,
                attachment_pt: *point,
                ..Default::default()
            });
    }
    message
}

fn detach_to_inventory(agent: Agent, item: Uuid) -> DetachAttachmentIntoInv {
    let mut message = DetachAttachmentIntoInv::default();
    message.object_data.agent_id = agent.agent_id;
    message.object_data.item_id = item;
    message
}

/// Rezzes one box and returns the prim the region reported for it.
///
/// The walk is told [`Wanted::Box`]: what it waits for is a prim on the ground,
/// and a box noted as an attachment would be detached by the cleanup, which the
/// pin refuses at 918 and leaves on the ground.
async fn rez_box(
    session: &mut Session,
    known: &mut Known,
    made: &mut Made,
    at: Vec3,
) -> Result<SeenObject, String> {
    send(session, &world::box_at(session.agent(), at, BOX_SCALE)).await?;
    Ok(wait_prims(session, known, made, Wanted::Box, 1)
        .await?
        .remove(0))
}

/// Takes a copy of one prim and returns the item the copy added to Objects.
async fn take_copy(
    http: &reqwest::Client,
    session: &mut Session,
    known: &mut Known,
    folder: Uuid,
    local_id: u32,
) -> Result<Uuid, String> {
    let before = items(http, session, folder).await?;
    send(session, &world::take_copy(session.agent(), local_id)).await?;
    let budget = Instant::now() + WAIT;
    while Instant::now() < budget {
        let poll = Instant::now() + POLL;
        while Instant::now() < poll {
            drive(session).await?;
            if let Some(alert) = scan(session, known).alert {
                return Err(format!("the take-copy was refused with \"{alert}\""));
            }
        }
        let now = items(http, session, folder).await?;
        if let Some((_, item)) = now.iter().find(|entry| !before.contains(entry)) {
            return Ok(*item);
        }
    }
    Err("the take-copy added no item to Objects".into())
}

/// Detaches what is still worn and takes what is still on the ground off it,
/// and reports what it did. Best effort: a region that has already closed the
/// session answers with an error the caller folds into the failure it is
/// reporting, and a discarded one would print `ok` for a handle the region
/// never received — which is what the Ferroan run's own line did while the
/// object stayed worn.
///
/// A list made on a circuit other than this session's is refused rather than
/// used. The region reuses local ids between circuits, so a number the first
/// session handed out can name an object the second one assigned to somebody
/// else, and sending `ObjectDetach` or `ObjectDrop` with it would take that
/// object off its owner or delete it.
///
/// What it returns on success is a count of the handles it sent, not a claim
/// that the region obeyed: the reply to a detach or a delete is an object
/// update, and reading one back is the capture compare's job, not this one's.
/// What it can report is a send that failed and nothing else — the cleanup
/// reads no alert back, so a region that refused a detach is not visible here.
async fn put_away(session: &mut Session, made: &Made) -> Result<String, String> {
    let agent = session.agent();
    if !made.owned_by(agent) {
        return Err("the list belongs to a circuit this session is not".to_owned());
    }
    let mut sent = 0usize;
    let mut failed = Vec::new();
    for local_id in &made.worn {
        sent += 1;
        if let Err(error) = send(session, &detach(agent, *local_id)).await {
            failed.push(format!("detach {local_id}: {error}"));
        }
    }
    for local_id in made.prims.iter().rev() {
        sent += 1;
        if let Err(error) = send(session, &world::delete_object(agent, *local_id)).await {
            failed.push(format!("delete {local_id}: {error}"));
        }
    }
    if let Err(error) = drive(session).await {
        failed.push(format!("the drive after them: {error}"));
    }
    if failed.is_empty() {
        return Ok(format!("{sent} handle(s) sent, none failed to send"));
    }
    Err(format!(
        "{sent} handle(s) sent, {} failed to send: {}",
        failed.len(),
        failed.join("; ")
    ))
}

/// The first walk: two boxes, two copies, and the six packets.
///
/// `made` is the caller's, not this function's: every prim it rezzes and every
/// attachment it wears is noted as it happens, so a step that fails part way
/// leaves the caller holding what the walk already put in the region. Returning
/// the `Made` alongside an `Err` would not do that — the `?` at the call site
/// discards it before the caller's own `put_away` ever sees it — and neither
/// would noting only after each step returns, because a step that fails has
/// already seen the object it could not finish with. So [`settle`] and
/// [`wait_prims`] take the list too and note into it as they scan.
async fn wear_and_drive(
    http: &reqwest::Client,
    session: &mut Session,
    login: &LoginResponse,
    made: &mut Made,
) -> Result<(), String> {
    let folder = objects_folder(login)?;
    let mut known = Known::new();
    // This first settle warms `known`, so a leftover from an earlier run of the
    // same account is not counted as one of this run's objects. It notes into
    // `made` as any settle does, so if this run then fails, the leftover is
    // taken off the avatar too rather than left for the next one.
    settle(session, &mut known, made).await?;
    // The agent does not change inside one walk, and hoisting it keeps the
    // borrow of `session` that `send` takes free of the message builders.
    let agent = session.agent();

    // 1. Two boxes on the ground. Noted as ground prims by the walks inside
    // `rez_box` as they scanned, and again here from what the step asked for;
    // `Made::note` ignores the repeat rather than deleting one box twice.
    let first = rez_box(session, &mut known, made, FIRST_AT).await?;
    let second = rez_box(session, &mut known, made, SECOND_AT).await?;
    made.note(&[first, second]);

    // 2. A copy of each into Objects.
    let first_item = take_copy(http, session, &mut known, folder, first.local_id).await?;
    let second_item = take_copy(http, session, &mut known, folder, second.local_id).await?;

    // 3. 395: wear the first copy at LeftHand.
    send(session, &rez_item(agent, first_item, LEFT_HAND)).await?;
    let rezzed = wait_prims(session, &mut known, made, Wanted::Attachment, 1).await?;
    // The walk already noted the prim as worn; what the step adds is the ground
    // list, so a detach that the region refuses still ends in a delete.
    made.note(&rezzed);
    let worn = rezzed[0].local_id;

    // 4. 113: take it back off into the inventory. A real `FromItemID`, so
    // the pin kills the group and updates the item's asset.
    send(session, &detach(agent, worn)).await?;
    settle(session, &mut known, made).await?;
    made.unwear(worn);

    // 5. 396: wear both copies at once, at two points.
    send(
        session,
        &rez_items(agent, &[(first_item, LEFT_HAND), (second_item, CHEST)]),
    )
    .await?;
    // The walk noted both prims as worn before it could fail on the count; what
    // the step adds is the ground list, so a detach the region refuses still
    // ends in a delete.
    let mut pair = wait_prims(session, &mut known, made, Wanted::Attachment, 2).await?;
    made.note(&pair);
    // The pair carries no id the run chose. `RezMultipleAttachmentsFromInventory`
    // walks the list and calls `RezSingleAttachmentFromInventory` for each entry
    // (`AttachmentsModule.cs` 802-813), and each rez builds a fresh group under
    // a fresh random uuid (`RezSingleAttachmentFromInventoryInternal`,
    // `AttachmentsModule.cs` 1279-1310: `m_invAccessModule.RezObject` returns
    // the new `SceneObjectGroup`, and the pin's own log names it by `grp.UUID`).
    // Local ids are handed out in the same order, so the lower local id is the
    // first item's and the higher is the second's.
    pair.sort_by_key(|prim| prim.local_id);
    if pair[0].local_id == pair[1].local_id {
        return Err("the 396 reported the same local id twice".into());
    }
    let kept = pair[0].local_id;
    let gone = pair[1].local_id;

    // 6. 397: take the second one back into the inventory by its item id.
    send(session, &detach_to_inventory(agent, second_item)).await?;
    settle(session, &mut known, made).await?;
    made.unwear(gone);

    // 7. 114: drop the first one. It has a real `FromItemID`, so the pin
    // deletes the item, tells the viewer, and puts the object on the ground.
    send(session, &to_ground(agent, kept)).await?;
    settle(session, &mut known, made).await?;
    made.unwear(kept);

    // 8. 112: wear the dropped object again, now that it is on the ground and
    // no longer an attachment. This is the one the second arrival rezzes.
    send(session, &attach(agent, RIGHT_HAND, kept)).await?;
    settle(session, &mut known, made).await?;
    made.wear(kept);

    // 9. Take the two ground boxes away. They have served their turn — the
    // copies in step 2 are what the 395, the 396 and the 112 worked on — and
    // leaving them would put three objects in front of the second arrival walk
    // instead of the one this scenario is about.
    for local_id in [first.local_id, second.local_id] {
        send(session, &world::delete_object(agent, local_id)).await?;
    }
    settle(session, &mut known, made).await?;

    // 10. Let the queued appearance save reach the avatar service.
    let budget = Instant::now() + SAVE;
    while Instant::now() < budget {
        drive(session).await?;
        scan(session, &mut known);
    }
    Ok(())
}

/// The second walk: the arrival rezzes what the first walk left worn, and the
/// ground boxes are gone, so exactly one object comes back.
///
/// Both walks it calls take `made` and note into it as they scan, so the
/// arrival's own ids are in the put-away list before either of them can leave
/// by an error: a walk that saw the wrong number of objects, one that never
/// went quiet, or one the region refused all leave nothing worn behind. Both are
/// told [`Wanted::Attachment`], since what the arrival rezzes is an attachment
/// and the detach is what ends one: it clears the appearance row and rewrites
/// the item (`AttachmentsModule.cs` 970 and 975), the same end step 4 drives.
/// What the two return is used for the count and for nothing else.
async fn arrive_wearing(session: &mut Session, made: &mut Made) -> Result<usize, String> {
    let mut known = Known::new();
    let found = wait_prims(session, &mut known, made, Wanted::Attachment, 1).await?;
    let settled = settle(session, &mut known, made).await?;
    let total = found.len() + settled.len();
    if total != 1 {
        return Err(format!(
            "the second arrival walk reported {total} objects, not the 1 the first walk left worn"
        ));
    }
    Ok(total)
}

pub(super) async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut session, login) = enter(http, harness, &harness.owner, "last").await?;
    let mut made = Made::for_session(session.agent());
    let outcome = async {
        wear_and_drive(http, &mut session, &login, &mut made).await?;
        leave(harness, &mut session, &harness.owner).await?;
        let (second, _) = enter(http, harness, &harness.owner, "last").await?;
        session = second;
        // The second circuit hands out its own local ids, and everything the
        // first walk made is either already deleted — step 9 took the two ground
        // boxes away — or about to be rezzed by this arrival, which notes its own
        // ids as it sees them. So the list is emptied and re-keyed at the swap
        // instead of carried across it: the first circuit's numbers on the second
        // session would name whatever the region gave them to, which `put_away`
        // refuses.
        made = Made::for_session(session.agent());
        let worn = arrive_wearing(&mut session, &mut made).await?;
        leave(harness, &mut session, &harness.owner).await?;
        Ok::<usize, String>(worn)
    }
    .await;
    match outcome {
        Ok(worn) => Ok(format!(
            "attach: pass (the second arrival walk rezzed {worn} object, the one the 112 left worn)"
        )),
        Err(error) => {
            // The put-away line carries its own summary rather than an `ok`, so
            // a red run says how many handles the cleanup sent and names the
            // ones whose send failed. A refusal from the region is not among
            // them: the cleanup reads no alert back.
            let away = match put_away(&mut session, &made).await {
                Ok(summary) => summary,
                Err(text) => text,
            };
            let left = outcome_of(leave(harness, &mut session, &harness.owner).await);
            Err(format!("{error} (put away: {away}; logged out: {left})"))
        }
    }
}

fn outcome_of(result: Result<(), String>) -> String {
    match result {
        Ok(()) => "ok".to_owned(),
        Err(text) => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_points_are_the_pins_own_enum_values() {
        // The pin's `AttachmentPoint` in enum order: Default 0, Chest 1, Skull
        // 2, LeftShoulder 3, RightShoulder 4, LeftHand 5, RightHand 6.
        assert_eq!((CHEST, LEFT_HAND, RIGHT_HAND), (1, 5, 6));
        // `HasPrivateAttachmentPoint` (SceneObjectGroup.cs 467) is the 31..=38
        // HUD range, and it is what diverts the kill and the update away from
        // the bystanders. None of the three may sit inside it.
        for point in [CHEST, LEFT_HAND, RIGHT_HAND] {
            assert!(!(31..=38).contains(&point), "{point} is a HUD point");
        }
    }

    #[test]
    fn the_built_packets_carry_the_agent_the_item_and_the_point() {
        let agent = Agent {
            agent_id: Uuid::from_u128(9),
            session_id: Uuid::from_u128(8),
            circuit_code: 0,
        };
        let message = attach(agent, LEFT_HAND, 7);
        assert_eq!(message.agent_data.agent_id, agent.agent_id);
        assert_eq!(message.agent_data.session_id, agent.session_id);
        assert_eq!(message.agent_data.attachment_point, LEFT_HAND);
        assert_eq!(message.object_data.len(), 1);
        assert_eq!(message.object_data[0].object_local_id, 7);

        // The pin ignores `HeaderData` entirely (LLClientView.cs 9396–9397,
        // which reads only `ItemID` and `AttachmentPt`), but the packet's own
        // block count has to agree with the blocks it carries.
        let message = rez_items(
            agent,
            &[(Uuid::from_u128(1), CHEST), (Uuid::from_u128(2), LEFT_HAND)],
        );
        assert_eq!(message.header_data.total_objects, 2);
        assert_eq!(message.object_data.len(), 2);
        assert_eq!(message.object_data[1].attachment_pt, LEFT_HAND);
        // Five asked for, four on the wire: the template's block limit.
        let five: Vec<(Uuid, u8)> = (0..5)
            .map(|n| (Uuid::from_u128(3 + n as u128), CHEST))
            .collect();
        let message = rez_items(agent, &five);
        assert_eq!(message.object_data.len(), 4);
        assert_eq!(message.header_data.total_objects, 4);

        let message = detach_to_inventory(agent, Uuid::from_u128(3));
        assert_eq!(message.object_data.agent_id, agent.agent_id);
        assert_eq!(message.object_data.item_id, Uuid::from_u128(3));
    }

    #[test]
    fn a_worn_list_tracks_what_the_run_has_to_put_away() {
        let mut made = Made::default();
        made.note(&[SeenObject {
            local_id: 4,
            full_id: Uuid::from_u128(1),
            position: [0.0; 3],
            scale: [0.0; 3],
            pcode: world::PCODE_PRIM,
            rotation: [0.0, 0.0, 0.0, 1.0],
        }]);
        made.wear(4);
        made.wear(4);
        assert_eq!(made.worn, vec![4]);
        made.unwear(4);
        assert!(made.worn.is_empty());
        assert_eq!(made.prims, vec![4]);
    }

    #[test]
    fn a_scan_that_arrived_with_a_refusal_is_still_put_away() {
        let mut made = Made::for_session(Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 3,
        });
        // One scan of the inbox holding both an object and an alert. A walk
        // refuses the step and leaves by its `?`, and the object it saw is in
        // the list before it does. The same scan shape serves a budget that ran
        // out and a count that came up short, since either leaves the same way.
        let seen = Scan {
            prims: vec![SeenObject {
                local_id: 11,
                full_id: Uuid::from_u128(5),
                position: [0.0; 3],
                scale: [0.0; 3],
                pcode: world::PCODE_PRIM,
                rotation: [0.0, 0.0, 0.0, 1.0],
            }],
            alert: Some("no".to_owned()),
        };
        note_scan(&mut made, &seen, Wanted::Attachment);
        assert_eq!(made.worn, vec![11]);
        assert!(
            made.prims.is_empty(),
            "an attachment is detached into the inventory, not deleted"
        );
        // A second scan of the same object adds nothing. A walk will not report
        // one twice — `known` holds it — but a duplicate would send two detaches
        // and leave the region refusing the second.
        note_scan(&mut made, &seen, Wanted::Attachment);
        assert_eq!(made.worn, vec![11]);
    }

    #[test]
    fn a_box_a_walk_scanned_is_noted_as_a_ground_prim() {
        let mut made = Made::for_session(Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 3,
        });
        // `rez_box` waits for a prim on the ground and tells the walk so, because
        // the walk cannot read it off the update: both a box and an attachment
        // arrive as a prim object update. The classification is the whole
        // cleanup. Noted as an attachment the box is sent a `113`, which the pin
        // refuses at `AttachmentsModule.cs` 918 — its `AttachedAvatar` is the
        // zero id rather than this agent's — and it stays on the ground; noted
        // as a ground prim it is sent the delete that takes it away.
        let seen = Scan {
            prims: vec![SeenObject {
                local_id: 20,
                full_id: Uuid::from_u128(6),
                position: [0.0; 3],
                scale: [0.0; 3],
                pcode: world::PCODE_PRIM,
                rotation: [0.0, 0.0, 0.0, 1.0],
            }],
            alert: None,
        };
        note_scan(&mut made, &seen, Wanted::Box);
        assert_eq!(made.prims, vec![20]);
        assert!(made.worn.is_empty(), "a box is deleted, not detached");
        // The step that called the walk notes what it asked for as well, and the
        // repeat has to be ignored rather than turned into a second delete the
        // region refuses, which would report a good cleanup as a refusal.
        note_scan(&mut made, &seen, Wanted::Box);
        made.note(&seen.prims);
        assert_eq!(made.prims, vec![20]);
    }

    #[test]
    fn a_list_made_on_one_circuit_is_not_put_away_on_another() {
        let first = Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 42,
        };
        // The same account logging in again. The agent id is the account's, and
        // the session id and the circuit code are the region's, a fresh one of
        // each per login; all three travel in the packets the cleanup sends.
        let second = Agent {
            session_id: Uuid::from_u128(3),
            ..first
        };
        let mut made = Made::for_session(first);
        made.note(&[SeenObject {
            local_id: 4,
            full_id: Uuid::from_u128(1),
            position: [0.0; 3],
            scale: [0.0; 3],
            pcode: world::PCODE_PRIM,
            rotation: [0.0, 0.0, 0.0, 1.0],
        }]);
        made.wear(4);
        assert!(made.owned_by(first), "the circuit that made the list");

        // The region hands out local ids per circuit, so on the second session
        // the number 4 may name an object this run never touched. The list made
        // on the first is refused there rather than used on it.
        assert!(!made.owned_by(second), "the closed circuit's own list");

        // The swap empties and re-keys in one step: nothing is left to put away
        // from the first circuit, and the second circuit's numbers are the ones
        // the cleanup may use.
        let mut rekeyed = Made::for_session(second);
        assert!(rekeyed.prims.is_empty());
        assert!(rekeyed.worn.is_empty());
        assert!(rekeyed.owned_by(second));
        rekeyed.wear(4);
        assert!(rekeyed.owned_by(second));
        assert!(!rekeyed.owned_by(first));

        // A list that never claimed a circuit belongs to no session, so a run
        // that reached the cleanup without one reports the refusal instead of
        // claiming a clean put away.
        assert!(!Made::default().owned_by(second));
    }
}
