// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Transfer/InventoryTransferModule.cs
//     (OnGridInstantMessage 413-518: the recipient search at 416-422, the
//      InventoryOffered arm 429-471 and the TaskInventoryOffered arm 472-506 —
//      the two reads of the recipient's own copy, the two bulk updates, the two
//      bucket rewrites and the two posts. The four answer cases at 507-512 and
//      the switch's `default: break;` at 515-516 belong to
//      `crate::grid_arms`, which is the subscription this worker serves)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendBulkUpdateInventory 2843-2853 and the two doors it splits an
//      InventoryNodeBase into: SendBulkUpdateInventoryItem 2855-2859 for an item
//      and SendBulkUpdateInventoryFolder 2692-2724 for a folder, and
//      SendBulkUpdateInventoryFolderRecursive 2726-2780, the walk whose 2730 adds
//      the folder's block before the read at 2738 and whose recursion into the
//      subfolders 2771-2775 is what the walk collects)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (SendBulkUpdateInventoryItem 466-516, the item's element on the agent's own
//      event queue and the random transaction 474 draws when the caller passes
//      none)
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//     (GetItem 536-561 and GetFolder 630-648, the caught-failure nulls both reads
//      answer; GetFolderContent 201-237 and GetMultipleFoldersContent 239-326, the
//      two shapes of the contents read a folder's bulk update makes — each answers
//      null only at 215-216 and 248-249's `CheckReturn`, and each catches everything
//      else and returns the collection 203-208 and the array 241 built)
//   Source/OpenSim.Services.Interfaces/IInventoryService.cs
//     (GetItem 176 and GetFolder 190, the two members the read at 445, 457,
//      483 and 491 goes through and the two `InventoryClient` answers)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's inventory-offer worker (Q907): one long-lived task that reads the
//! recipient's own copy, seats the bulk update and then posts the offer, for the
//! two dialogs [`crate::grid_arms`]'s inventory arm admits and cannot finish
//! itself.
//!
//! # Why a worker
//!
//! `InventoryTransferModule.OnGridInstantMessage` 429-471 (`InventoryOffered`)
//! and 472-506 (`TaskInventoryOffered`) each read the copy the sender is offering
//! out of the recipient's own inventory — `scene.InventoryService.GetFolder` at
//! 445 or 483, `GetItem` at 457 or 491 — send a bulk update of only that node at
//! 451 or 461, rewrite `im.binaryBucket` in place and post at 469 or 504. Every
//! one of those runs where the event manager invoked the subscription, which at
//! the pin is inside the sending region's request, so the reads are two HTTP calls
//! into the inventory service and the sender waits for them.
//!
//! Ferroan cannot do that in either of the two places the arm runs. The frame
//! thread does no I/O (D39), so the read is not there; and the dispatch point runs
//! on the HTTP task, whose [`Subscriber::receive`](crate::incoming_message::Subscriber::receive)
//! is synchronous and may not block, so the read is not there either. What is left
//! is a region-side worker, the shape [`crate::response_drive`], [`crate::give_drive`]
//! and [`crate::iar_drive`] are, and the queue in front of it is `im.grid-offer-jobs`
//! ([`OFFER_JOBS`]). One task takes jobs in order, so two offers to one recipient
//! are answered in the order the grid sent them and no offer is answered by a task
//! of its own.
//!
//! # What one job does
//!
//! [`plan_grid_offer`] is the arm's and this worker's shared reading of the
//! message, and it is the whole of 424's switch as far as the two offers go:
//! [`Plan::NotMine`] for a dialog the arm does not admit, [`Plan::Return`] for the
//! four the pin returns from before any read — 431's short bucket, 436's link or
//! link folder and 474's empty one — and [`Plan::Read`] for the two it does,
//! carrying the node to read, the bucket the delivery will carry and whether the
//! offer is posted when the read answers nothing.
//!
//! The arm answers [`Plan::Return`] without queueing, because the pin made no
//! service call and posted nothing and there is no work to owe. [`Plan::Read`]
//! goes to the worker, which reads, and then:
//!
//! * an **item** takes `SendBulkUpdateInventoryItem` 2855-2859's door — one LLSD
//!   element on the recipient's own event queue, built by
//!   [`ferroan_scene::iar::item_event`] over the row read back, with the random
//!   transaction `EventQueueGetHandlers.cs` 474 draws because 451 and 461 pass
//!   none;
//! * a **folder** takes `SendBulkUpdateInventoryFolder` 2692-2724's door — the
//!   recursive walk's `BulkUpdateInventory` packets, which is the same walk
//!   [`crate::iar_drive`] runs for an IAR load and runs here through its own
//!   [`fetch_tree`](crate::iar_drive::fetch_tree) and
//!   [`folder_packets`](ferroan_scene::iar::folder_packets), under the same two
//!   ceilings and reporting them under this caller's own route;
//! * a **null read** owes nothing, and whether that stops the offer is the one
//!   difference between the two dialogs: 447-448 and 459-460 return before 469 for
//!   `InventoryOffered`, where 485-486 and 493-495 skip the bulk update and 504
//!   still posts for `TaskInventoryOffered`. That is [`Plan::Read`]'s
//!   `posts_without_a_copy`.
//!
//! A walk that was **refused** is not a walk that failed, and the two are not one
//! answer. `GetFolderContent` (`XInventoryServicesConnector.cs` 201-237) answers
//! null at 215-216 and at 215-216 only — when `CheckReturn` is false — and the
//! pin's walk dereferences that null at `LLClientView.cs` 2739 and throws, so the
//! exception leaves `OnGridInstantMessage` before 469 or 504,
//! `EventManager.cs` 2136-2140 catches it and **nothing is posted**, for either
//! dialog. A timeout, a connection failure, an HTTP error status or an unparseable
//! reply is a different answer: 231-234 catches it and 236 returns the collection
//! 203-208 built, which for a read that never parsed is the empty one, so 2730's
//! folder block goes out with no contents and 469 or 504 still posts.
//! [`Delivery::Nothing`] is the refusal, and it is also what a refused ceiling
//! answers. [`iar_drive::fetch_tree`](crate::iar_drive::fetch_tree) draws the line
//! for both callers and the two offers' socket cases witness it.
//!
//! # The order, and the slot
//!
//! The bulk update and the offer are one post,
//! [`TerrainFrame::offer_delivered`], and not two, because the order is the
//! observable and only one channel holds it. The pin writes both to the recipient's
//! own client; Ferroan's two doors are an event-queue sink and the frame's request
//! channel, and a viewer told of the offer before the copy arrived would be offered
//! an item it cannot see. One request applied on the frame thread is the order the
//! pin writes, and [`Scene::deliver_offer`](crate::grid_arms) is the only place
//! that order is written.
//!
//! The job carries the [`FramePermit`] `im.grid-inflight` gave the message, so one
//! offer holds one slot from the presence read through the service read, the walk
//! and the post, and gives it to the frame with it. Every exit drops it:
//! [`Plan::Return`] and [`Delivery::Nothing`] drop it here, a stopped frame refuses
//! the post and drops the request it built, [`TerrainFrame::stop`] drops the
//! requests already queued, and a closed channel drops the value it carried. No
//! path leaves a slot held by work the frame will never do.
//!
//! # What this worker does not do
//!
//! It does not re-check the recipient's presence, which
//! [`TerrainFrame::iar_bulk_update`] does for an IAR load. The handler's presence
//! search answered that the recipient is seated before the offer was raised, and
//! the pin re-checks nothing between the read and the two writes either; a
//! recipient who leaves in between takes the frame's missing-viewer branch and an
//! element reaches a queue nobody polls, as it does at the pin.
//!
//! It does not answer the sending region. 402-411 and 409 set `successful` from
//! the presence search, so the reply is written before this worker runs and is
//! `TRUE` whatever it decides; [`crate::incoming_message::Outcome::Owed`] is what
//! keeps the handler's `FALSE` branch off an offer it has already admitted.

use std::sync::Arc;

use ferroan_scene::FramePermit;
use ferroan_scene::TerrainFrame;
use ferroan_scene::iar::{folder_packets, item_event};
use ferroan_scene::inventory_transfer::{
    ASSET_TYPE_FOLDER, ASSET_TYPE_LINK, ASSET_TYPE_LINK_FOLDER, BUCKET_MIN, BUCKET_REWRITTEN,
    DIALOG_INVENTORY_OFFERED, DIALOG_TASK_INVENTORY_OFFERED, OfferUpdate,
};
use uuid::Uuid;

use crate::iar_drive::{
    FetchTreeError, MAX_WALK_FOLDERS, MAX_WALK_ITEMS, WalkTree, fetch_tree, push_folder, push_item,
};
use crate::incoming_message::deliver_offer;
use crate::instant_message::GridInstantMessage;
use crate::inventory::{InvFolder, InvItem, InventoryClient};

/// Inventory offers the region has admitted and this worker has not answered yet
/// (`im.grid-offer-jobs`).
///
/// Sixteen, the depth `region.response-jobs`, `region.inventory-op-jobs` and
/// `region.notecard-fetch-jobs` give the region's other three inventory and fetch
/// workers, and for the same reason: one long-lived task drains the queue, the
/// frame thread does no I/O, and a full queue refuses before any service call is
/// made. One job is one offer and not one service call: a folder offer's walk is
/// one job, and a walk's own counts are bounded by `iar.walk-folders` and
/// `iar.walk-items`, which is the same walk [`crate::iar_drive`] runs.
pub const OFFER_JOBS: usize = 16;

/// The route the walk's two ceilings report under when this worker runs them.
/// `iar.walk-folders` and `iar.walk-items` are the walk's bounds and not
/// [`crate::iar_drive`]'s, and a readout that named the IAR drive for an offer
/// would send a reader to the wrong module.
const ROUTE: &str = "grid-im-offer";

/// One grid inventory offer the arm admitted and the worker has not answered.
///
/// The message is the arm's own copy, bucket and all: [`Subscriber::receive`] is
/// handed it by reference, the read may answer seconds later, and the delivery
/// needs every field the wire carried because 469 and 504 post `im` as it stands
/// apart from the one field each rewrite touches. The bucket is the largest field
/// and it is bounded by `im.bucket-bytes` before the raise, so the copy is bounded
/// too.
pub struct OfferJob {
    /// The message as the wire carried it, with the dialog the arm admitted.
    pub message: GridInstantMessage,
    /// The message's slot at the frame, which straddles the read and the post.
    pub permit: Option<FramePermit>,
}

/// What [`plan_grid_offer`] decided about one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// 424's switch reaches no case for this dialog, which is 515's
    /// `default: break;` and not this arm's business.
    NotMine,
    /// The pin returned before any service call: 431's bucket shorter than
    /// seventeen bytes, 436's `Link` or `LinkFolder` asset type, or 474's empty
    /// one. Nothing is read, no bulk update is sent and no message is posted, for
    /// either dialog.
    Return,
    /// The pin reads the recipient's own copy, and the rest follows the read.
    Read {
        /// The node 445, 457, 483 or 491 reads, by the id 443, 455, 482 or 490
        /// names.
        target: Target,
        /// The shape 465-467 or 499-502 leaves `im.binaryBucket` holding, and not
        /// its final bytes on dialog 4: 465-467 writes the asset type byte and
        /// then `copyID`, which is 450's and 462's — the id of the row the service
        /// answered — and [`offer_job`] writes that over this bucket's own id
        /// after the read. 499-502 keeps the asset type byte alone and this is
        /// final for it. A bucket longer than one chunk is cut to it.
        bucket: Vec<u8>,
        /// Whether 504 posts when the read answered nothing. `TaskInventoryOffered`
        /// does — 485-486 and 493-495 skip the bulk update and fall through to 504
        /// — and `InventoryOffered` does not, because 447-448 and 459-460 return
        /// before 469.
        posts_without_a_copy: bool,
    },
}

/// The node one offer's read asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// `GetItem(recipientID, itemID)` at 457 or 491.
    Item(Uuid),
    /// `GetFolder(recipientID, folderID)` at 445 or 483.
    Folder(Uuid),
}

/// The two offers' reading of one message, `InventoryTransferModule.cs` 424-506.
///
/// Pure, and the arm, the worker and the fixture replay all read it: the arm uses
/// [`Plan::Return`] to answer without queueing, the worker uses [`Plan::Read`] to
/// read and post, and
/// `crates/ferroan-region/tests/instant_message_fixtures.rs` recomputes the
/// recorded bucket and the recorded order from it, so the three cannot drift.
///
/// `(AssetType)im.binaryBucket[0]` at 435 and 478 casts the byte to the
/// `sbyte`-backed enum, so a byte above 127 reads as a negative type and matches
/// none of the three the switch names — the same cast
/// [`ferroan_scene::inventory_transfer::plan_offer`] makes for the local give
/// path, and the reason the comparison is against `i8` and not `u8`.
///
/// Unlike that path this reads no nil test. `GiveInventoryItem` 219-223 refuses a
/// zero item id and 180-185 refuses a zero folder id before either read, and the
/// grid arm has no such test at 441-463 or 480-497: a nil id is offered, the read
/// asks the service for it, and the service answers null, which is 447-448's or
/// 459-460's return for one dialog and 485-486's or 493-495's skipped update for
/// the other.
pub fn plan_grid_offer(dialog: u8, bucket: &[u8], session: Uuid) -> Plan {
    match dialog {
        DIALOG_INVENTORY_OFFERED => {
            // 431: `if (im.binaryBucket.Length < 17) return;`
            if bucket.len() < BUCKET_MIN {
                return Plan::Return;
            }
            // 435-437: the asset type, and the two link types the case refuses.
            // Unlike the local give path's 168-176 these two write nothing and
            // alert nobody; they simply return.
            let asset_type = bucket[0] as i8;
            if asset_type == ASSET_TYPE_LINK || asset_type == ASSET_TYPE_LINK_FOLDER {
                return Plan::Return;
            }
            // 443 and 455's `new UUID(im.binaryBucket, 1)`, in the hyphenated
            // text's own order. The length is 431's and not this line's.
            let mut raw = [0u8; 16];
            raw.copy_from_slice(&bucket[1..BUCKET_MIN]);
            let id = Uuid::from_bytes(raw);
            // 465-467: `im.binaryBucket = new byte[17]; [0] = (byte)assetType;
            // copyID.ToBytes(im.binaryBucket, 1);`. What this holds is 466's type
            // byte over the id 443 and 455 read — the shape of the rewrite and not
            // its bytes, because `copyID` is 450's and 462's, the row's own id, and
            // [`offer_job`] writes that over the second chunk once the read has
            // answered. A recorded line carries only the length and the length is
            // seventeen either way, so the case that tells the two ids apart is
            // `fixtures/instant-message/cases.json`'s `off-item`, whose node is not
            // the id its bucket names.
            let mut delivered = Vec::with_capacity(BUCKET_REWRITTEN);
            delivered.push(bucket[0]);
            delivered.extend_from_slice(id.as_bytes());
            Plan::Read {
                target: if asset_type == ASSET_TYPE_FOLDER {
                    Target::Folder(id)
                } else {
                    Target::Item(id)
                },
                bucket: delivered,
                posts_without_a_copy: false,
            }
        }
        DIALOG_TASK_INVENTORY_OFFERED => {
            // 474: `if (im.binaryBucket.Length < 1) return;`, the only guard this
            // case has.
            if bucket.is_empty() {
                return Plan::Return;
            }
            // 478's asset type, and 482 and 490's id — which is `im.imSessionID`
            // and not the bucket, so the bucket's own bytes past the first name
            // nothing this case reads.
            let asset_type = bucket[0] as i8;
            let target = if asset_type == ASSET_TYPE_FOLDER {
                Target::Folder(session)
            } else {
                Target::Item(session)
            };
            // 499-502: `Byte[] bucket = new Byte[1]; bucket[0] = im.binaryBucket[0];
            // im.binaryBucket = bucket;` — the comment above it says why, "this
            // may be 17 chars long here".
            Plan::Read {
                target,
                bucket: vec![bucket[0]],
                posts_without_a_copy: true,
            }
        }
        _ => Plan::NotMine,
    }
}

/// What the recipient's own inventory answered the read.
#[derive(Debug)]
enum Read {
    /// `GetItem` 536-561 answered a row.
    Item(InvItem),
    /// `GetFolder` 630-648 answered a row.
    Folder(InvFolder),
    /// The service answered null, a refusal or an exception its connector caught,
    /// or the read failed at the transport. 447-448 and 459-460 return on the
    /// first and 485-486 and 493-495 skip the update on it; [`InventoryClient`]'s
    /// own documentation is that a transport error is the same answer, as the
    /// pin's caught exception is.
    Missing,
}

impl Read {
    /// 450's and 462's `copyID`, which 467 writes into the rewritten bucket: the
    /// id of the row the service answered, and not the id 443 or 455 read out of
    /// the bucket. The connector's two row builders both take it from the reply's
    /// own `ID` cell — `BuildItem` 761, which `GetItem` reaches through `ReadItem`
    /// 743-749, and `BuildFolder` 724, which `GetFolder` reaches at 640 — so a
    /// service answering a row of another id answers the pin's bucket with that
    /// id. The two agree in practice only because each read asks for one row by
    /// the id it names (`GetItem` 544, `GetFolder` 634), and the pin does not rely
    /// on that: it writes what came back.
    fn copy_id(&self) -> Option<Uuid> {
        match self {
            Read::Item(item) => Some(item.id),
            Read::Folder(folder) => Some(folder.id),
            Read::Missing => None,
        }
    }
}

/// What one offer owes the recipient.
#[derive(Debug)]
enum Delivery {
    /// 469 or 504 posts, with or without the bulk update 451 or 461 owed.
    Post(Option<OfferUpdate>),
    /// The pin returned before 469 or 504, or threw out of the walk and left the
    /// case at `EventManager.cs` 2136-2140's catch. Nothing is posted.
    Nothing,
}

/// The region's offer worker: one task, the queue's one receiver.
///
/// The handle is what [`crate::startup`] holds so a region that is shutting down
/// can stop the task; the queue's own receiver ending is the other way it ends,
/// and a dropped sender closes it.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<OfferJob>,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, inventory).await })
}

/// The queue's one loop. Jobs are answered one at a time and in order, which is
/// what keeps two offers to one recipient in the order the grid sent them and what
/// keeps one offer's walk's service calls from interleaving with another's.
async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<OfferJob>,
    inventory: InventoryClient,
) {
    while let Some(job) = inbox.recv().await {
        offer_job(&frame, &inventory, job).await;
    }
}

/// One offer, end to end: the read, the bulk update, the rewritten bucket and the
/// post. Split out from [`run`] so a test can drive it against a service without a
/// queue, and so the worker's own loop stays the three lines it is.
async fn offer_job(frame: &Arc<TerrainFrame>, inventory: &InventoryClient, job: OfferJob) {
    let plan = plan_grid_offer(
        job.message.dialog,
        &job.message.binary_bucket,
        job.message.im_session_id,
    );
    let Plan::Read {
        target,
        bucket,
        posts_without_a_copy,
    } = plan
    else {
        // 431, 436, 474 and 424's switch. The arm answers these without queueing,
        // so reaching here is the queue's own doing and not a second reading of the
        // message; `job.permit` drops with `job` and the slot goes back.
        return;
    };
    let found = read(inventory, job.message.to_agent_id, target).await;
    // 450's and 462's `copyID`, taken before the match below moves `found`. It is
    // read on every dialog and used on one: 499-502 keeps the type byte alone and
    // never reaches 467's `copyID.ToBytes`.
    let copy_id = found.copy_id();
    let delivery = match found {
        Read::Item(item) => {
            // 451 and 461's `SendBulkUpdateInventory(item)`, which `LLClientView.cs`
            // 2845-2846 hands to 2855-2859 and that to `EventQueueGetHandlers.cs`
            // 466-516. The transaction is 474's `UUID.Random()`, drawn because 451
            // and 461 pass none.
            let pushed = push_item(&item);
            Delivery::Post(Some(OfferUpdate::Element(item_event(
                job.message.to_agent_id,
                &pushed,
                Uuid::new_v4(),
            ))))
        }
        Read::Folder(folder) => match walk(inventory, job.message.to_agent_id, &folder).await {
            Some(packets) => Delivery::Post(Some(OfferUpdate::Packets(packets))),
            // The walk was refused, which is the pin's throw at the one null
            // `GetFolderContent` answers (215-216), and the exception leaves the
            // case before 469 or 504. A read that *failed* is not here: the
            // connector caught it and answered the empty collection 236 returns,
            // so the walk sent the folder's block and the offer is posted behind
            // it — which is what `walk` now does with one.
            None => Delivery::Nothing,
        },
        Read::Missing => {
            if posts_without_a_copy {
                // 485-486 and 493-495: the update is skipped and 504 posts.
                Delivery::Post(None)
            } else {
                // 447-448 and 459-460: the case returns.
                Delivery::Nothing
            }
        }
    };
    let Delivery::Post(update) = delivery else {
        // Nothing is posted, so nothing owes the slot: it drops with `job`.
        return;
    };
    // 465-467 and 499-502's rewrite, applied to the arm's copy of the message so
    // the post carries what 469 or 504 would have posted. 499-502 keeps the type
    // byte alone and the plan already holds that byte for this dialog; 465-467
    // writes `copyID` and not the id the bucket named, so the row the service
    // answered is what goes in after the type byte. The two ids agree whenever the
    // service answers the row the read asked for, which is every row a conforming
    // one has, and the pin does not rely on that: it writes what came back.
    let dialog = job.message.dialog;
    let mut delivered = job.message;
    delivered.binary_bucket = match (dialog, copy_id) {
        (DIALOG_INVENTORY_OFFERED, Some(id)) => {
            // The plan holds exactly [`BUCKET_REWRITTEN`] bytes for this dialog
            // and its first is 466's type byte, which is why this indexes without
            // a guard: 431's short bucket reached [`Plan::Return`] above and
            // `plan_grid_offer` cannot produce another shape for the case.
            let mut rewritten = Vec::with_capacity(BUCKET_REWRITTEN);
            rewritten.push(bucket[0]);
            rewritten.extend_from_slice(id.as_bytes());
            rewritten
        }
        _ => bucket,
    };
    // [`deliver_offer`] warned if the frame refused the post, and the request it
    // built went with the slot. The reply was written before this worker ran and is
    // the presence search's either way.
    deliver_offer(frame, &delivered, update, job.permit);
}

/// The recipient's own copy of the node the offer names, 445, 457, 483 or 491.
async fn read(inventory: &InventoryClient, recipient: Uuid, target: Target) -> Read {
    let found: Result<Option<Read>, _> = match target {
        Target::Item(id) => inventory
            .get_item(recipient, id)
            .await
            .map(|item| item.map(Read::Item)),
        Target::Folder(id) => inventory
            .folder(recipient, id)
            .await
            .map(|folder| folder.map(Read::Folder)),
    };
    match found {
        Ok(Some(found)) => found,
        Ok(None) => Read::Missing,
        Err(error) => {
            // The pin's connector catches what the service throws and answers null
            // (536-561, 630-648), so the pin is silent here and this is not: a
            // transport failure is a region's own problem and a readout has to name
            // it. What the offer does about it is the pin's — a missing copy.
            tracing::warn!(
                "ferroan-region: the inventory service failed reading the {target:?} of {recipient} an offer names: {error}; the pin's connector answers null"
            );
            Read::Missing
        }
    }
}

/// `SendBulkUpdateInventoryFolder` 2692-2724's packets for one folder, or `None`
/// when the walk was refused at 215-216 or a ceiling refused it. A contents read
/// that *failed* is not one of the two: the connector answers the empty collection
/// and the folder's block goes out with nothing in it.
///
/// The walk is [`crate::iar_drive`]'s and not a second copy of it: the pin's
/// `SendBulkUpdateInventoryFolderRecursive` 2726-2780 is the same recursion the
/// IAR load's push runs, the same `GetFolderContent` per folder, and the same two
/// counts a region has to bound because the packets accumulate in one `Vec` before
/// the frame seats them. Those counts report `iar.walk-folders` and
/// `iar.walk-items` under this worker's own [`ROUTE`], which is the walk's bound
/// and not the IAR drive's.
async fn walk(
    inventory: &InventoryClient,
    recipient: Uuid,
    folder: &InvFolder,
) -> Option<Vec<ferroan_protocol::msgs::BulkUpdateInventory>> {
    let root = push_folder(folder);
    let mut tree: WalkTree = match fetch_tree(
        inventory,
        recipient,
        folder.id,
        MAX_WALK_FOLDERS,
        MAX_WALK_ITEMS,
        ROUTE,
    )
    .await
    {
        Ok(tree) => tree,
        Err(FetchTreeError::TooManyFolders) => {
            // `refuse` has already reported `iar.walk-folders`.
            tracing::warn!(
                "ferroan-region: the walk of an offered folder {id} of {recipient} passed the folder ceiling and the offer was not posted",
                id = folder.id
            );
            return None;
        }
        Err(FetchTreeError::TooManyItems) => {
            // `refuse` has already reported `iar.walk-items`.
            tracing::warn!(
                "ferroan-region: the walk of an offered folder {id} of {recipient} passed the item ceiling and the offer was not posted",
                id = folder.id
            );
            return None;
        }
        Err(FetchTreeError::Refused) => {
            // 215-216's `CheckReturn` false is the one null `GetFolderContent`
            // answers, and the pin's walk dereferences it at 2739 and throws,
            // which leaves `OnGridInstantMessage` before 469 or 504.
            tracing::warn!(
                "ferroan-region: the inventory service refused the contents of an offered folder {id} of {recipient}; the pin's walk throws and the offer is not posted",
                id = folder.id
            );
            return None;
        }
    };
    // 2696: the transaction is drawn once and every packet of the walk carries it,
    // as `SendBulkUpdateInventoryFolderRecursive` passes the one id down.
    Some(folder_packets(recipient, &root, &mut tree, Uuid::new_v4()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One node's id: the byte 435's cast reads, the id 443 and 455 read at offset
    /// 1 and the id 482 and 490 read from the session for dialog 9.
    fn node() -> Uuid {
        Uuid::parse_str("00000000-0000-0000-0000-000000000008").expect("a uuid")
    }

    /// A bucket shaped the way 431 admits one: the asset type byte and a node's
    /// sixteen bytes at offset 1.
    fn bucket(asset_type: i8, id: Uuid) -> Vec<u8> {
        let mut bucket = vec![asset_type as u8];
        bucket.extend_from_slice(id.as_bytes());
        bucket
    }

    /// 431: a bucket shorter than seventeen bytes returns for `InventoryOffered`,
    /// and reads nothing. 474's guard is one byte and not seventeen, so the same
    /// bucket is read by `TaskInventoryOffered` at every length above zero.
    #[test]
    fn a_short_bucket_returns_before_any_read() {
        for length in 0..BUCKET_MIN {
            let bucket = vec![ASSET_TYPE_FOLDER as u8; length];
            assert_eq!(
                plan_grid_offer(DIALOG_INVENTORY_OFFERED, &bucket, node()),
                Plan::Return,
                "{length} bytes"
            );
            if length == 0 {
                assert_eq!(
                    plan_grid_offer(DIALOG_TASK_INVENTORY_OFFERED, &bucket, node()),
                    Plan::Return
                );
            } else {
                assert_eq!(
                    plan_grid_offer(DIALOG_TASK_INVENTORY_OFFERED, &bucket, node()),
                    Plan::Read {
                        target: Target::Folder(node()),
                        bucket: vec![ASSET_TYPE_FOLDER as u8],
                        posts_without_a_copy: true,
                    },
                    "{length} bytes"
                );
            }
        }
    }

    /// 436: the two link types return for `InventoryOffered`, and 478-497 has no
    /// such test, so a link reaches `TaskInventoryOffered`'s read as an item.
    #[test]
    fn a_link_is_refused_by_the_offer_and_read_by_the_task() {
        for asset_type in [ASSET_TYPE_LINK, ASSET_TYPE_LINK_FOLDER] {
            assert_eq!(
                plan_grid_offer(
                    DIALOG_INVENTORY_OFFERED,
                    &bucket(asset_type, node()),
                    node()
                ),
                Plan::Return
            );
        }
        assert_eq!(
            plan_grid_offer(
                DIALOG_TASK_INVENTORY_OFFERED,
                &bucket(ASSET_TYPE_LINK, node()),
                node()
            ),
            Plan::Read {
                target: Target::Item(node()),
                bucket: vec![ASSET_TYPE_LINK as u8],
                posts_without_a_copy: true,
            }
        );
    }

    /// 441-452 and 453-463: the folder branch reads the folder and the item branch
    /// reads the item, both at offset 1, and 465-467 leaves seventeen bytes behind
    /// whichever it was.
    #[test]
    fn the_offer_reads_the_node_the_bucket_names_and_rewrites_the_bucket() {
        let folder_bucket = bucket(ASSET_TYPE_FOLDER, node());
        let folder_plan = plan_grid_offer(DIALOG_INVENTORY_OFFERED, &folder_bucket, node());
        assert_eq!(
            folder_plan,
            Plan::Read {
                target: Target::Folder(node()),
                bucket: folder_bucket.clone(),
                posts_without_a_copy: false,
            }
        );

        assert_eq!(
            plan_grid_offer(DIALOG_INVENTORY_OFFERED, &bucket(1, node()), node()),
            Plan::Read {
                target: Target::Item(node()),
                bucket: bucket(1, node()),
                posts_without_a_copy: false,
            }
        );

        // The plan's bucket is seventeen bytes whatever arrived, and its second
        // half is the node the read asked for. It is not what 469 posts: 467 writes
        // `copyID`, the row's own id, over it and that is [`offer_job`]'s.
        match folder_plan {
            Plan::Read { bucket, .. } => {
                assert_eq!(bucket.len(), BUCKET_REWRITTEN);
                assert_eq!(&bucket[1..], node().as_bytes());
            }
            _ => unreachable!("the plan asserted above"),
        }
    }

    /// A bucket longer than one chunk arrives from a viewer that chunked it the way
    /// the local give path's 190-195 admits, and 465-467 cuts it to the first
    /// chunk. The grid arm has no chunk gate of its own.
    #[test]
    fn a_chunked_offer_bucket_is_cut_to_its_first_chunk() {
        let mut chunked = bucket(ASSET_TYPE_FOLDER, node());
        chunked.extend_from_slice(&[0u8; 16]);
        assert_eq!(
            plan_grid_offer(DIALOG_INVENTORY_OFFERED, &chunked, node()),
            Plan::Read {
                target: Target::Folder(node()),
                bucket: chunked[..BUCKET_MIN].to_vec(),
                posts_without_a_copy: false,
            }
        );
    }

    /// 472-502: the task offer reads `im.imSessionID` and not the bucket, and
    /// leaves one byte behind whatever the bucket held.
    #[test]
    fn the_task_offer_reads_the_session_and_keeps_one_byte() {
        let mut bucket = bucket(ASSET_TYPE_FOLDER, node());
        assert_eq!(
            plan_grid_offer(DIALOG_TASK_INVENTORY_OFFERED, &bucket, node()),
            Plan::Read {
                target: Target::Folder(node()),
                bucket: vec![ASSET_TYPE_FOLDER as u8],
                posts_without_a_copy: true,
            }
        );
        // The bucket's own bytes past the first name nothing this case reads, so a
        // different id there does not change the target.
        bucket[1..].copy_from_slice(Uuid::nil().as_bytes());
        assert_eq!(
            plan_grid_offer(DIALOG_TASK_INVENTORY_OFFERED, &bucket, node()),
            Plan::Read {
                target: Target::Folder(node()),
                bucket: vec![ASSET_TYPE_FOLDER as u8],
                posts_without_a_copy: true,
            }
        );
    }

    /// 424's switch and 515's `default: break;`: a dialog the arm does not admit is
    /// not this worker's, and the arm answers [`Plan::NotMine`] as a refusal.
    #[test]
    fn a_dialog_the_switch_does_not_name_is_not_an_offer() {
        for dialog in [0u8, 3, 5, 6, 10, 11, 19, 22, 25, 26, 250] {
            assert_eq!(
                plan_grid_offer(dialog, &bucket(ASSET_TYPE_FOLDER, node()), node()),
                Plan::NotMine,
                "dialog {dialog}"
            );
        }
    }

    /// 435 and 478's cast reads a byte above 127 as a negative type, which matches
    /// none of the three the switch names, so it falls to the item branch and the
    /// read asks for it. [`bucket`] takes the signed type the cast produces, so the
    /// wire's `0x80` is written here as `-128`.
    #[test]
    fn a_high_asset_type_byte_reads_as_a_negative_type() {
        assert_eq!(
            plan_grid_offer(DIALOG_INVENTORY_OFFERED, &bucket(-128, node()), node()),
            Plan::Read {
                target: Target::Item(node()),
                bucket: bucket(-128, node()),
                posts_without_a_copy: false,
            }
        );
    }

    /// 465-467's shape, and the only part of it [`plan_grid_offer`] can hold. The
    /// pin builds `folderID`/`itemID` from the bucket, reads the row that id names,
    /// takes `copyID` from that row — `BuildItem` 761 and `BuildFolder` 724 both
    /// parse it out of the reply — and writes it back, and the plan has not read
    /// anything yet, so it holds 466's type byte over 443's and 455's id and
    /// [`offer_job`] writes the row's over the second chunk once the read has
    /// answered. What this fixes is the length and the byte order: seventeen bytes
    /// whatever arrived, cut to the first chunk when more did, and
    /// `new UUID(im.binaryBucket, 1)` reading the hyphenated text's own order,
    /// which is `Uuid::as_bytes`'s — the order the local give path's port already
    /// fixed against a recording
    /// (`crates/ferroan-scene/src/inventory_transfer.rs` 2604-2618). The two ids
    /// are the same for every row a conforming service answers, so the case that
    /// tells them apart is `an_item_offer_sends_the_row_the_service_answered` in
    /// `crates/ferroan-region/tests/grid_instant_message.rs`.
    #[test]
    fn the_plans_bucket_is_the_incoming_first_chunk_and_not_its_final_bytes() {
        let mut incoming = vec![ASSET_TYPE_FOLDER as u8];
        incoming.extend_from_slice(node().as_bytes());
        incoming.extend_from_slice(&[0xAB; 40]);
        match plan_grid_offer(DIALOG_INVENTORY_OFFERED, &incoming, node()) {
            Plan::Read { bucket, .. } => assert_eq!(bucket, incoming[..BUCKET_MIN]),
            _ => unreachable!("the bucket is long enough and the type is a folder"),
        }
    }
}
