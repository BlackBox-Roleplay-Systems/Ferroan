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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (GiveInventoryItem 1206-1444, AddInventoryItem 614-672,
//      GiveInventoryFolder 1470-1590 — the recursive variant 1470-1523 and
//      the id-set variant 1525-1590 the module calls)
//   Source/OpenSim.Framework/InventoryItemBase.cs
//     (the creation-date field initialiser 391)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's give worker for the frame's admitted inventory offers (Q625,
//! P5.32, and the folder branch Q626, P5.33): one task drains the queue the
//! way the pin's packet handler runs `Scene.GiveInventoryItem` and
//! `Scene.GiveInventoryFolder` to completion, because the frame thread does no
//! I/O (D39). Each job reads the sender's item, builds the copy the frame's
//! own plan describes, resolves the folder the copy lands in, stores it,
//! removes a no-copy source, and posts the answer back through
//! [`TerrainFrame::give_done`], which queues the recipient's bulk-update
//! element and then their instant message. A folder job copies the folder,
//! gives the bucket's named items through the same item give, walks the copies
//! for the recipient's bulk-update packets (`LLClientView.SendBulkUpdateInventoryFolder`,
//! which [`ferroan_scene::iar::folder_packets`] reproduces), and posts the
//! folder, the packets and the per-item refusal alerts. C# runs each give on
//! the packet's own handler thread and unqueued; the queue is Ferroan's bound
//! (`region.give-jobs`), and a job it refuses or this worker drops leaves the
//! item in the sender's folder and the recipient uninformed.
//!
//! The decisions and the two encodings are the frame's
//! (`ferroan_scene::inventory_transfer`); this worker holds the service calls
//! and the order the pin makes them in, which `fixtures/give/cases.json`'s
//! `calls` array records. A refusal the scene records is posted back as
//! [`GiveOutcome::Refused`] and the frame alerts the sender with it
//! (`InventoryTransferModule.cs` 234). A transport failure is the pin's null:
//! the inventory connector catches its own request exceptions
//! (`XInventoryServicesConnector.cs` 536–561) and answers null, so an outage
//! reads as a missing item and the sender is told `Item not found: <id>.`
//! The folder branch's reads differ per method, and each is handled the way
//! its own connector answers: `GetFolder` catches and answers null (630-650),
//! so an outage reads as a missing folder; `GetFolderContent` catches and
//! answers an empty collection (201-239), so an outage reads as a folder with
//! nothing in it; a refused `GetFolderContent` (`CheckReturn` false) answers
//! null (215-216) and the pin's `foreach` over it throws (1508, 1565), which
//! stops the give where it stands — the copies stored before it stay, the
//! per-item refusal alerts the pin had already sent (1512, 1578) still reach
//! the sender, and no packet or message is posted, which is what
//! [`FolderResult::Halted`] reproduces;
//! `AddFolder` does not catch (344-358), so its transport failure throws the
//! same way and stops the job; and the item give's own `AddInventoryItem`
//! throw stops it too, since neither 1577's nor 1510's call carries a `try`
//! and one level down the throw escapes the recursion at 1519 with it
//! (Q771's review round).
//!
//! `Scene.AddInventoryItem`'s `ChangePlacement` branch — the alert and the
//! remove-and-re-add a viewer gets when the first `AddItem` was refused and the
//! fallback moved the item (658–662, the method at 674) — is posted here as on
//! every other road (Q941 FIX 1). The pin calls the shared add with
//! `trigger=false` at 1431 and 661 sits outside that test, so a give's fallback
//! sends the three exactly as a create's does: [`give_service`] matches the
//! add's outcome, resolves the notice through
//! [`crate::take_drive::placement_notice`] and posts it through
//! [`TerrainFrame::inventory_placement`] before the 1433–1440 removal runs — the
//! order 661-inside-1431 gives. What the
//! pin does on this road is still odd, and is reproduced rather than fixed:
//! `originalFolder.IsNotZero()` is true on every path that reaches 661 because
//! 1398–1421 has just filled the folder in, so the recipient is told to remove
//! an item it never received and re-add one it did. `docs/found/Q625.md` records
//! the branch and `docs/found/Q941.md` the messages; `add_inventory_item`'s own
//! doc carries the same measurement.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_diag::{
    Kind, REGION_GIVE_FOLDERS, REGION_GIVE_ITEMS, REGION_GIVE_WALK_FOLDERS, REGION_GIVE_WALK_ITEMS,
    refuse,
};
use ferroan_scene::TerrainFrame;
use ferroan_scene::iar::{FolderContents, IarFolderContents, PushFolder, PushItem, folder_packets};
use ferroan_scene::inventory_transfer::{
    CopyInput, FolderCopy, FolderGiven, FolderTarget, GiveCopy, GiveJob, GiveOutcome, GiveSource,
    GiveTarget, REFUSE_NO_FOLDER, REFUSE_NO_FOLDER_GIVE, copy_item, denied_give_folder_type,
    folder_type_defined, refuse_item_not_found, removes_source,
};
use uuid::Uuid;

use crate::inventory::{InvFolder, InvItem, InventoryClient};

/// Spawn the one give worker. The inbox comes from
/// [`TerrainFrame::give_inbox`]; `propagate` and `bypass` are the region's
/// `Permissions.PropagatePermissions()` and `Permissions.BypassPermissions()`
/// answers, which the copy's masks (1270) and the no-copy removal (1433) both
/// read. Shutdown aborts the task, as it aborts the rez worker: a give in
/// flight is abandoned the way the pin's handler thread dies with the process.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<GiveJob>,
    inventory: InventoryClient,
    propagate: bool,
    bypass: bool,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, inventory, propagate, bypass).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<GiveJob>,
    inventory: InventoryClient,
    propagate: bool,
    bypass: bool,
) {
    while let Some(job) = inbox.recv().await {
        give_job(job, &frame, &inventory, propagate, bypass).await;
    }
}

/// One admitted offer: the service sequence, then the answer posted back. A
/// folder job that stopped midway — the pin's null-collection throw, an
/// `AddFolder` transport failure, an item give whose store threw, or one of
/// the job's ceilings — posts the alerts it had already raised: the copies
/// stored before the stop stay with the recipient, the per-item refusal alerts
/// the pin had sent when its throw came (1512, 1578) still reach the sender,
/// and no packet or message is posted — the state the pin's own throw leaves.
async fn give_job(
    job: GiveJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    propagate: bool,
    bypass: bool,
) {
    let offer = &job.offer;
    let outcome = match &job.target {
        GiveTarget::Item(item_id) => {
            give_service(
                frame,
                *item_id,
                offer.sender,
                offer.recipient,
                // 1188-1191: the module's item branch calls the four
                // argument overload, which passes `UUID.Zero` — the worker
                // resolves the folder at 1398-1421.
                Uuid::nil(),
                inventory,
                propagate,
                bypass,
            )
            .await
        }
        GiveTarget::Folder(target) => {
            match give_folder_service(
                frame,
                target,
                offer.sender,
                offer.recipient,
                inventory,
                propagate,
                bypass,
                MAX_GIVE_FOLDERS,
                MAX_GIVE_ITEMS,
            )
            .await
            {
                FolderResult::Refused(text) => GiveOutcome::Refused(text),
                FolderResult::Given(given) => GiveOutcome::FolderGiven(given),
                FolderResult::Halted { alerts } => GiveOutcome::FolderHalted { alerts },
            }
        }
    };
    if let Err(error) = frame.give_done(job, outcome) {
        tracing::warn!("ferroan-region: the give outcome was not posted: {error}");
    }
}

/// The service half of one admitted offer, in the pin's order. Split out from
/// [`give_job`] so a test can drive the reads, the store and the removal
/// against a service; `frame` is the one the placement notice rides — a
/// successful fallback posts 661's three viewer messages through it before the
/// no-copy removal below runs, the order 661-inside-1431 gives, and a frame
/// with no seat answers the closed 677 gate and posts nothing. The answer is
/// the one [`TerrainFrame::give_done`] takes.
///
/// `folder` is `GiveInventoryItem`'s `recipientFolderId` (1206-1207): zero on
/// the module's item branch, which resolves the folder at 1398-1421, and the
/// new folder's id on the folder branch (1510, 1568, 1577), which stores every
/// copy there and skips the resolution — the copy's folder is not zero, so
/// 1398's test fails.
#[allow(clippy::too_many_arguments)]
pub async fn give_service(
    frame: &TerrainFrame,
    item_id: Uuid,
    sender: Uuid,
    recipient: Uuid,
    folder: Uuid,
    inventory: &InventoryClient,
    propagate: bool,
    bypass: bool,
) -> GiveOutcome {
    // 1217: `InventoryService.GetItem(senderId, itemId)`.
    let item = match inventory.get_item(sender, item_id).await {
        Ok(Some(item)) => item,
        Ok(None) => return GiveOutcome::Refused(refuse_item_not_found(item_id)),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the inventory service failed for item {item_id}: {error}; the pin's connector answers null"
            );
            return GiveOutcome::Refused(refuse_item_not_found(item_id));
        }
    };

    // 1254-1268 and 1270-1396: the copy and its masks. The folder is left
    // zero here and resolved below, as the pin does at 1398.
    let source = GiveSource {
        asset_id: item.asset_id,
        name: item.name.clone(),
        description: item.description.clone(),
        asset_type: item.asset_type,
        inv_type: item.inv_type,
        current_permissions: item.current_permissions,
        next_permissions: item.next_permissions,
        everyone_permissions: item.everyone_permissions,
        base_permissions: item.base_permissions,
        group_permissions: item.group_permissions,
        flags: item.flags,
        creator_id: item.creator_id.clone(),
        creator_data: item.creator_data.clone(),
        owner: item.owner,
        // 1267: `ExperienceID = item.ExperienceID`.
        experience_id: item.experience_id,
    };
    let input = CopyInput {
        recipient,
        sender,
        folder,
        propagate,
        bypass,
        id: Uuid::new_v4(),
        creation_date: unix_seconds(),
    };
    let mut copy = match copy_item(&source, &input) {
        Ok(copy) => copy,
        Err(text) => return GiveOutcome::Refused(text),
    };

    // 1398-1421: the folder the copy lands in. A type lookup the service
    // answers with nothing, or one the asset type has no folder for, falls
    // through to the root; neither gives the scene's refusal.
    if copy.folder.is_nil() {
        let mut found = None;
        if folder_type_defined(copy.asset_type as i8) {
            found = match inventory.folder_for_type(recipient, copy.asset_type).await {
                Ok(folder) => folder,
                Err(error) => {
                    // Q912 FIX 2 made this read throwing, which is what the
                    // pin's connector always was: `GetFolderForType`
                    // (`XInventoryServicesConnector.cs` 190–199) catches
                    // nothing and `MakePostDicRequest` rethrows at 847. The
                    // give is not one of that finding's three handlers, so the
                    // fold stays and what it costs is recorded here: the pin's
                    // throw at 1402 leaves `GiveInventoryItem` and nothing is
                    // given, where this falls through to the root.
                    tracing::warn!(
                        "ferroan-region: the folder-for-type read failed for {recipient}: {error}; the give falls through to the root, where the pin's throw leaves the method"
                    );
                    None
                }
            };
        }
        match found {
            Some(folder) => copy.folder = folder.id,
            None => match inventory.root_folder(recipient).await {
                Ok(Some(root)) => copy.folder = root.id,
                Ok(None) => return GiveOutcome::Refused(REFUSE_NO_FOLDER.to_owned()),
                Err(error) => {
                    // As the type lookup above: `GetRootFolder` (180–188)
                    // catches nothing and the pin's throw at 1410 leaves
                    // `GiveInventoryItem`. Refusing is the nearer of the two
                    // roads, since nothing is given either way, and Q912 FIX 2
                    // does not name the give.
                    tracing::warn!(
                        "ferroan-region: the root-folder read failed for {recipient}: {error}; the give refuses, where the pin's throw leaves the method"
                    );
                    return GiveOutcome::Refused(REFUSE_NO_FOLDER.to_owned());
                }
            },
        }
    }

    // 1429-1431: `TransferInventoryAssets` has no subscriber on a stock region
    // (only the Hypergrid inventory access module takes one), and
    // `AddInventoryItem` stores the copy.
    match add_inventory_item(&mut copy, inventory).await {
        GiveAdd::Moved { folder } => {
            // 661, inside the add 1431 called and ahead of the removal below:
            // the recipient is told where the copy landed before the offer
            // continues, and the give's own answer through `give_done` follows
            // the three on the frame's one channel, as the module's reply
            // follows the method at the pin. The seat resolves inside
            // `placement_notice` before 680's read; a closed 677 gate — no seat
            // holds the recipient — answers no notice and posts nothing, as the
            // pin's `return` at 677 does.
            let reply = crate::buy_drive::create_update_item(&to_inv_item(&copy));
            if let Some(notice) =
                crate::take_drive::placement_notice(frame, inventory, &reply, &folder).await
                && let Err(error) = frame.inventory_placement(notice)
            {
                tracing::error!(
                    "ferroan-region: the placement of given item {} was not posted: {error}; the recipient is not told which folder it went to",
                    copy.id
                );
            }
        }
        GiveAdd::Stored | GiveAdd::Refused => {}
        GiveAdd::AddThrew => {
            // 1431's throw leaves `GiveInventoryItem` ahead of 1433-1440, so the
            // removal below does not run. The copy is with the service if the
            // throw was 652's and was never stored if it was 616's, and the
            // assets moved at 1429 in either case.
            return GiveOutcome::AddThrew;
        }
    }

    // 1433-1440: a source the recipient may not copy is removed after the copy
    // is stored, and kept when permissions are bypassed.
    if removes_source(&source, bypass)
        && let Err(error) = inventory.delete_items(sender, &[item_id]).await
    {
        tracing::warn!(
            "ferroan-region: the no-copy source {item_id} was not removed: {error}; the copy is stored either way"
        );
    }

    // The pin ignores `AddInventoryItem`'s answer at 1431 and returns the copy
    // alike, so a refused store still gives the recipient the bulk update and
    // the message (`fixtures/give/cases.json`, `folder-add-fails`), and the
    // removal above runs whatever the store **answered** (1433-1440). A store
    // that threw is not an answer and is the arm above, which returns before
    // this line: the pin never reaches 1433 with one.
    GiveOutcome::Given(copy)
}

/// The folder branch's service result (Q626). [`FolderResult::Halted`] is the
/// pin's own throw state, reached four ways: a `GetFolderContent` the service
/// refused (`CheckReturn` false, `XInventoryServicesConnector.cs` 215-216)
/// answers null and the pin's `foreach` over it throws (1508, 1565); an
/// `AddFolder` transport failure throws the same way (the connector does not
/// catch there, 344-358); an item give whose `AddInventoryItem` threw escapes
/// 1577's or 1510's call and, one level down, the recursion at 1519 with it
/// (Q771's review round); and one of the job's ceilings stops it
/// ([`MAX_GIVE_FOLDERS`], [`MAX_GIVE_ITEMS`], the walk's two). The copies
/// stored before the stop stay with the recipient and no packet or message is
/// posted, but the halted job carries the per-item refusal alerts it raised on
/// the way out (1512, 1578): the pin's `SendAgentAlertMessage` had already
/// sent them when its throw came, so Ferroan's queued delivery sends them at
/// the job's end. The ceiling is reported once through ferroan-diag.
#[derive(Debug)]
enum FolderResult {
    /// The scene's refusal, alerted to the sender: a missing folder, the
    /// folder id absent from the bucket's set, a system folder type, or no
    /// root for the recipient (1530-1555, answered null and alerted at 204).
    Refused(String),
    /// The folder copy, the walk's packets and the per-item alerts.
    Given(FolderGiven),
    /// The give stopped where the pin's throw would; the alerts it had
    /// already raised (1512, 1578) travel out with it, and no packet or
    /// message is posted.
    Halted { alerts: Vec<String> },
}

/// The most folders one folder-give job holds (Q626): the copies
/// `GiveInventoryFolder` stores, one per folder of the sender's subtree, and
/// the most its pending queue holds — both charges read the same value, since
/// every processed folder can queue up to `inventory.content-rows` children
/// and the queue would otherwise grow toward the ceiling times that bound.
/// The same value as `iar.load-folders` and `iar.walk-folders` — the most
/// folders one IAR load can place — so a legitimately held tree never reaches
/// it. One row in `docs/LIMITS.md` (`region.give-folders`).
const MAX_GIVE_FOLDERS: usize = 65_536;

/// The most items one folder-give job gives: every item of the sender's
/// subtree the bucket's id set names, each through the item give. The same
/// value and the same reason as [`MAX_GIVE_FOLDERS`]; one row in
/// `docs/LIMITS.md` (`region.give-items`).
const MAX_GIVE_ITEMS: usize = 65_536;

/// The most folder collections one folder-give job's bulk walk reads: the
/// `GetFolderContent` reads `SendBulkUpdateInventoryFolderRecursive` makes
/// over the copies it walks (`LLClientView.cs` 2738). The same value as
/// `iar.walk-folders`; one row in `docs/LIMITS.md`
/// (`region.give-walk-folders`). [`walk_copies`] takes the ceilings as
/// parameters, so its test injects a small one; the production call above
/// passes this value, which the real-path ceiling test pins on the wire.
const MAX_WALK_FOLDERS: usize = 65_536;

/// The most item rows one folder-give job's bulk walk collects into its
/// packets: the walk accumulates them before the frame delivers, as
/// `iar.walk-items` bounds the same accumulation for the IAR drive. The same
/// value; one row in `docs/LIMITS.md` (`region.give-walk-items`). Injected in
/// the test the same way [`MAX_WALK_FOLDERS`] is.
const MAX_WALK_ITEMS: usize = 65_536;

/// The folder branch's service half (1525-1590 for the folder the module
/// names, 1470-1523 for every folder below it), in the pin's order. The
/// recursion becomes an explicit stack visiting the same folders in the same
/// order — depth-first, children in storage order — because the pin's native
/// recursion can be as deep as the folder ceiling allows and a recursion that
/// deep overflows the worker's stack. A visited set closes the cycles that
/// pin's stack-overflow would have closed the hard way, and both the copies
/// and the pending queue are charged against the ceilings the caller passes,
/// so the queue — an outside-derived size — never grows toward the ceiling
/// times the per-read child bound.
#[allow(clippy::too_many_arguments)]
async fn give_folder_service(
    frame: &TerrainFrame,
    target: &FolderTarget,
    sender: Uuid,
    recipient: Uuid,
    inventory: &InventoryClient,
    propagate: bool,
    bypass: bool,
    max_folders: usize,
    max_items: usize,
) -> FolderResult {
    // 187-195's set, consumed as the give removes from it (1536, 1567, 1575).
    let mut ids = target.ids.clone();
    // The work stack: the sender's folder, and the new parent the copy lands
    // under once it is known. `Level::Top` is the 6 argument variant's folder;
    // `Level::Child` is a 5 argument recursion's.
    let mut stack: Vec<(Uuid, Level)> = vec![(target.folder_id, Level::Top)];
    // The source folders already processed. The pin's native recursion
    // stack-overflows on a cyclic sender subtree; this closes the cycle where
    // it would, as [`walk_copies`]' visited guard does for the walk, and keeps
    // a repeat visit from re-copying the folder.
    let mut visited: HashSet<Uuid> = HashSet::new();
    let mut top: Option<FolderCopy> = None;
    let mut alerts: Vec<String> = Vec::new();
    let mut folders_created = 0usize;
    let mut items_given = 0usize;

    while let Some((folder_id, level)) = stack.pop() {
        if !visited.insert(folder_id) {
            tracing::warn!(
                "ferroan-region: the sender's folder {folder_id} was already given; its repeat visit is closed as the pin's stack-overflow would close the cycle"
            );
            continue;
        }
        // 1529 (top) / 1474 (children): `GetFolder`. The connector catches
        // and answers null (630-650), so a transport failure and a refusal
        // read alike here: the top's null is the module's alert (202-206), a
        // child's null the pin logs and returns null from, which its caller
        // (1519, 1586) ignores — the child is skipped and its siblings go on.
        let folder = match inventory.folder(sender, folder_id).await {
            Ok(Some(folder)) => folder,
            // The connector folds a refusal and a transport failure into null
            // (630-650), so both read alike here; the log keeps the
            // distinction for the operator.
            result @ (Ok(None) | Err(_)) => {
                if let Level::Top = level {
                    return FolderResult::Refused(REFUSE_NO_FOLDER_GIVE.to_owned());
                }
                tracing::warn!(
                    "ferroan-region: the inventory service has no folder {folder_id} of {sender} ({result:?}); the child is skipped as the pin's null return is"
                );
                continue;
            }
        };
        // 1536-1537 (top): the folder's own id must be in the bucket's set —
        // the module put it there (187-188), so this fails only when the
        // service answers a folder under another id. The recursion's folders
        // are not filtered by the set: the 5 argument variant gives every item
        // below them (1508-1514).
        if let Level::Top = level
            && !ids.remove(&folder.id)
        {
            return FolderResult::Refused(REFUSE_NO_FOLDER_GIVE.to_owned());
        }
        // 1539-1543 (top) / 1481-1485 (children): the system folder types —
        // Trash, Lost and Found, Current Outfit, Inbox, Outbox, Suitcase and
        // the root. The pin checks this at 1539 ahead of the root read at
        // 1545, so a denied top folder is the module's alert and reaches no
        // further service; a denied child is the pin's logged null return,
        // skipped and its siblings gone on.
        if denied_give_folder_type(folder.type_code) {
            if let Level::Top = level {
                return FolderResult::Refused(REFUSE_NO_FOLDER_GIVE.to_owned());
            }
            tracing::warn!(
                "ferroan-region: folder {folder_id} of {sender} is of a refused type and its copy was not made"
            );
            continue;
        }
        // 1545-1555 (top) / 1487-1497 (children): the parent. The module
        // passes `UUID.Zero` (200), so the top copy lands under the
        // recipient's root; a child's parent is the copy made for its own
        // folder and no root is read. `GetRootFolder` does not catch
        // (180-188), so the pin throws on a transport failure; Ferroan reads
        // that as the null it answers on a refusal, the choice Q625's item
        // path makes for the same read.
        let parent = match level {
            Level::Top => match inventory.root_folder(recipient).await {
                Ok(Some(root)) => root.id,
                Ok(None) | Err(_) => {
                    return FolderResult::Refused(REFUSE_NO_FOLDER_GIVE.to_owned());
                }
            },
            Level::Child(parent) => parent,
        };
        // 1557-1560 (top) / 1499-1502 (children): the copy. The ceiling is
        // charged before the store, as every bound here is charged before the
        // work it bounds.
        if folders_created >= max_folders {
            refuse(
                REGION_GIVE_FOLDERS,
                Kind::Hard,
                max_folders as u64,
                (folders_created + 1) as u64,
                "give",
            );
            return FolderResult::Halted { alerts };
        }
        folders_created += 1;
        let new_folder = FolderCopy {
            id: Uuid::new_v4(),
            parent,
            // `folder.Type` (1559): the pin's `short`, which the inventory
            // client carries as the `i32` its reader narrows from the `short`
            // the connector parses (`XInventoryServicesConnector.cs` 720).
            type_: folder.type_code as i16,
            name: folder.name.clone(),
            version: folder.version,
        };
        if let Level::Top = level {
            top = Some(new_folder.clone());
        }
        // The pin discards `AddFolder`'s answer (1502, 1560); a refusal is
        // therefore no stop, and a transport failure throws where the
        // connector does not catch (344-358) — the job halts as the pin's
        // throw halts it.
        if let Err(error) = inventory
            .add_folder(&to_inv_folder(&new_folder, recipient))
            .await
        {
            tracing::warn!(
                "ferroan-region: the folder copy {} was not stored: {error}; the give stops as the pin's uncaught throw stops it",
                new_folder.id
            );
            return FolderResult::Halted { alerts };
        }
        // 1562 (top) / 1505 (children): `GetFolderContent`. A refusal answers
        // null (215-216) and the pin's `foreach` over it throws (1565, 1508)
        // — the job halts, the copies stored before it stay. A transport
        // failure answers an empty collection (the connector catches, 233-238)
        // — the folder simply has nothing in it and the give goes on.
        let (folders, items) = match inventory.folder_content(sender, folder_id).await {
            Ok(Some((folders, items))) => (folders, items),
            Ok(None) => {
                tracing::warn!(
                    "ferroan-region: the inventory service refused the content of folder {folder_id}; the give stops as the pin's null throw stops it"
                );
                return FolderResult::Halted { alerts };
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the inventory service failed for the content of folder {folder_id}: {error}; the connector's empty collection stands and the folder is copied empty"
                );
                (Vec::new(), Vec::new())
            }
        };
        // 1573-1580 (top) / 1508-1514 (children): the items. The top's are
        // filtered by the bucket's id set (1567, 1575 — `ids.Remove` admits
        // only the ids the viewer named); the recursion's are all given. Each
        // goes through the item give (P5.32) into the new folder, a refusal is
        // the per-item alert (1578, 1512) — the folder is still created, still
        // walked and still messaged — and a store that **threw** stops the
        // whole give, because 1577's and 1510's calls carry no `try` and the
        // pin's throw escapes the recursion (Q771's review round).
        for item in &items {
            if let Level::Top = level
                && !ids.remove(&item.id)
            {
                continue;
            }
            if items_given >= max_items {
                refuse(
                    REGION_GIVE_ITEMS,
                    Kind::Hard,
                    max_items as u64,
                    (items_given + 1) as u64,
                    "give",
                );
                return FolderResult::Halted { alerts };
            }
            items_given += 1;
            match give_service(
                frame,
                item.id,
                sender,
                recipient,
                new_folder.id,
                inventory,
                propagate,
                bypass,
            )
            .await
            {
                // The item give answered null and `message` holds its refusal,
                // which the pin alerts to the sender inside the walk (1578,
                // 1512); the folder is still created, still walked and still
                // messaged.
                GiveOutcome::Refused(text) => alerts.push(text),
                GiveOutcome::Given(_) => {}
                // Unreachable: `give_service` answers a folder outcome only for
                // a folder target, and this call passes the new folder's id,
                // which 1398's `IsZero()` test fills before 1431 runs. The log
                // keeps a future variant from passing silently, the way the
                // notice attachment's own folder-outcome arm does.
                GiveOutcome::FolderGiven(_) | GiveOutcome::FolderHalted { .. } => {
                    tracing::error!(
                        "ferroan-region: the give of item {} in {sender}'s folder {folder_id} answered a folder outcome, which the item branch does not produce; the walk goes on",
                        item.id
                    );
                }
                // 1577 (top) / 1510 (children): `AddInventoryItem` **threw**
                // inside the item give, and neither 1577's nor 1510's call
                // carries a `try`. On the top level the throw leaves the
                // `foreach` at 1573 and 1589's return with it; one level down
                // it leaves the recursive `GiveInventoryFolder` at 1519 and
                // with it the parent's own loop at 1584-1587, so a child's
                // failed store stops the whole give and not only that branch.
                // Either way the module's call at
                // `InventoryTransferModule.cs` 200 throws, and 213's bulk
                // update and 257's message never run: the copies stored before
                // the stop stay with the recipient and the partial folder is
                // not announced. The alerts the walk already raised travel out
                // with the halt.
                GiveOutcome::AddThrew => {
                    tracing::warn!(
                        "ferroan-region: the give of item {} in {sender}'s folder {folder_id} threw; the folder give stops as the pin's uncaught throw stops it, carrying {} alert(s) out with it",
                        item.id,
                        alerts.len()
                    );
                    return FolderResult::Halted { alerts };
                }
            }
        }
        // 1584-1587 (top) / 1517-1520 (children): the subfolders, pushed
        // reversed so the stack visits them in storage order. The pending
        // queue is charged against the same ceiling as the copies: every
        // processed folder can queue up to `inventory.content-rows` children,
        // and without this bound the stack — an outside-derived size — could
        // grow toward the ceiling times that bound before the per-folder
        // charge above ever fired. The pin keeps its pending folders on the
        // call stack, where its depth bound limits them instead.
        for child in folders.iter().rev() {
            if stack.len() >= max_folders {
                refuse(
                    REGION_GIVE_FOLDERS,
                    Kind::Hard,
                    max_folders as u64,
                    (stack.len() + 1) as u64,
                    "give",
                );
                return FolderResult::Halted { alerts };
            }
            stack.push((child.id, Level::Child(new_folder.id)));
        }
    }

    // 1589: the folder copy the module receives. The top entry always sets it
    // before any stop point, so a non-halted run always has one.
    let Some(folder) = top else {
        return FolderResult::Halted { alerts };
    };
    // 211-214: the bulk walk, for a recipient the pin could see when the offer
    // arrived (167). Ferroan's gate is that same predicate — `GetScenePresence`,
    // with no child check — asked of the frame at walk time: the offer crosses a
    // queue and only the frame thread holds the seats, so the pin's single read
    // at 167 becomes one query here. A stopped frame answers as an absent
    // recipient: the give itself is done (the folder is stored), the walk's
    // packets are dropped, and the frame sends it off-region (Q666). The walk carries
    // its own ceilings, and one that cannot complete stops the job the way the
    // pin's throw would — the folder is stored, the alerts the give raised are
    // carried out, and no packet or message is posted.
    let present = match frame.give_present(recipient) {
        Ok(query) => query.wait().await.unwrap_or(false),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the frame refused the presence query for {recipient}: {error}"
            );
            false
        }
    };
    let packets = if !present {
        Vec::new()
    } else {
        match walk_copies(
            recipient,
            &folder,
            inventory,
            MAX_WALK_FOLDERS,
            MAX_WALK_ITEMS,
        )
        .await
        {
            Ok(packets) => packets,
            Err(()) => return FolderResult::Halted { alerts },
        }
    };
    FolderResult::Given(FolderGiven {
        folder,
        packets,
        alerts,
    })
}

/// Which variant of `GiveInventoryFolder` a stack entry is: the 6 argument
/// one for the folder the module names (1525-1590), the 5 argument one for
/// every folder below it (1470-1523).
enum Level {
    Top,
    Child(Uuid),
}

/// The walk `SendBulkUpdateInventoryFolder` makes of the copies (Q626,
/// `LLClientView.cs` 2693-2776), over the collections read back through the
/// service the give stored them in. The pin's walk reads
/// `GetFolderContent(m_agentId, folder.ID)` per folder as it goes; this reads
/// the same collections up front in the same order — depth-first, the walk's
/// own stack order — because [`folder_packets`] is synchronous and the service
/// is not, and the packets do not depend on the read order. A cycle closes
/// where the pin's recursion stack-overflows. `Err` is the stop: a refused
/// collection is the pin's null dereference at 2738, and the ceilings are
/// Ferroan's bounds on the same accumulation `iar.walk-folders` and
/// `iar.walk-items` bound for the IAR drive.
async fn walk_copies(
    recipient: Uuid,
    root: &FolderCopy,
    inventory: &InventoryClient,
    max_folders: usize,
    max_items: usize,
) -> Result<Vec<ferroan_protocol::msgs::BulkUpdateInventory>, ()> {
    // 2696: `transationID ?? UUID.Random()` — one transaction per call, and
    // the module passes none.
    let transaction = Uuid::new_v4();
    let mut tree: HashMap<Uuid, FolderContents> = HashMap::new();
    let mut visited: HashSet<Uuid> = HashSet::new();
    let mut items_total = 0usize;
    let mut stack = vec![root.id];
    while let Some(id) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        if visited.len() > max_folders {
            refuse(
                REGION_GIVE_WALK_FOLDERS,
                Kind::Hard,
                max_folders as u64,
                visited.len() as u64,
                "give",
            );
            return Err(());
        }
        let (folders, items) = match inventory.folder_content(recipient, id).await {
            Ok(Some((folders, items))) => (folders, items),
            Ok(None) => {
                tracing::warn!(
                    "ferroan-region: the inventory service refused the content of the copy {id}; the walk stops as the pin's null dereference stops it"
                );
                return Err(());
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the inventory service failed for the content of the copy {id}: {error}; the connector's empty collection stands"
                );
                (Vec::new(), Vec::new())
            }
        };
        items_total = items_total.saturating_add(items.len());
        if items_total > max_items {
            refuse(
                REGION_GIVE_WALK_ITEMS,
                Kind::Hard,
                max_items as u64,
                items_total as u64,
                "give",
            );
            return Err(());
        }
        tree.insert(
            id,
            FolderContents {
                items: items.iter().map(push_item).collect(),
                folders: folders.iter().map(push_folder).collect(),
            },
        );
        // The pending bound, as `give_folder_service`'s queue carries: the
        // stack is an outside-derived size and every visited folder can queue
        // up to `inventory.content-rows` children, so the queue itself is
        // charged against the ceiling before a push past it.
        for sub in folders.iter().rev() {
            if stack.len() >= max_folders {
                refuse(
                    REGION_GIVE_WALK_FOLDERS,
                    Kind::Hard,
                    max_folders as u64,
                    (stack.len() + 1) as u64,
                    "give",
                );
                return Err(());
            }
            stack.push(sub.id);
        }
    }
    let root = PushFolder {
        id: root.id,
        parent: root.parent,
        // `GenerateBulkUpdateFolderDataBlock`'s `(sbyte)folder.Type`
        // (2789): the copy's own type, narrowed as the block narrows it.
        type_: root.type_ as i8,
        name: root.name.clone(),
    };
    Ok(folder_packets(
        recipient,
        &root,
        &mut CopyTree(tree),
        transaction,
    ))
}

/// The pre-fetched collections behind the walk's synchronous read, one read
/// per folder as `iar_drive`'s `WalkTree` serves it.
struct CopyTree(HashMap<Uuid, FolderContents>);

impl IarFolderContents for CopyTree {
    fn folder_content(&mut self, _agent: Uuid, folder: Uuid) -> FolderContents {
        match self.0.remove(&folder) {
            Some(contents) => contents,
            None => {
                // Every folder the fetch covered reads once, so a second read
                // is either a cycle closing (the fetch stopped it) or a read
                // outside the fetched set, a worker bug. Either way the walk
                // continues with the empty collection rather than panicking.
                tracing::warn!(
                    "ferroan-region: the give walk read folder {folder}, which the fetch did not cover"
                );
                FolderContents::default()
            }
        }
    }
}

/// `GenerateBulkUpdateFolderDataBlock`'s reading of a stored folder
/// (`LLClientView.cs` 2783-2797), as the walk carries it.
fn push_folder(folder: &InvFolder) -> PushFolder {
    PushFolder {
        id: folder.id,
        parent: folder.parent_id,
        // `(sbyte)folder.Type` (2789).
        type_: folder.type_code as i8,
        name: folder.name.clone(),
    }
}

/// `GenerateBulkUpdateItemDataBlock`'s reading of a stored item
/// (`LLClientView.cs` 2804-2841), as the walk carries it. The creator id is
/// the pin's `CreatorIdAsUuid` — `UUID.TryParse`'s acceptance, which
/// `ferroan_scene::omv_uuid` is — not `Uuid::parse_str`'s wider one: the two
/// part on a 32-digit text, which the pin parses and `parse_str` refuses.
fn push_item(item: &InvItem) -> PushItem {
    PushItem {
        item_id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        creator_id: ferroan_scene::omv_uuid(&item.creator_id),
        owner_id: item.owner,
        group_id: item.group_id,
        group_owned: item.group_owned,
        base_mask: item.base_permissions,
        owner_mask: item.current_permissions,
        group_mask: item.group_permissions,
        everyone_mask: item.everyone_permissions,
        next_owner_mask: item.next_permissions,
        asset_type: item.asset_type as i8,
        inv_type: item.inv_type as i8,
        flags: item.flags,
        sale_type: item.sale_type as u8,
        sale_price: item.sale_price,
        name: item.name.clone(),
        description: item.description.clone(),
        creation_date: item.creation_date,
    }
}

/// The stored row `AddFolder` posts for the copy (344-358): the connector's
/// dictionary form carries the parent, the type, the version, the name, the
/// owner and the id, and nothing else.
fn to_inv_folder(copy: &FolderCopy, recipient: Uuid) -> InvFolder {
    InvFolder {
        id: copy.id,
        parent_id: copy.parent,
        name: copy.name.clone(),
        type_code: i32::from(copy.type_),
        version: copy.version,
        owner: recipient,
    }
}

/// `Scene.AddInventoryItem(item, false)` (614-672): store the copy, and when
/// the service refuses, resolve a folder of the asset type or the root and
/// store again. The answer is the pin's own boolean — which `GiveInventoryItem`
/// discards at 1431 — refined into what 661 needs beyond it: the folder the
/// fallback landed the copy in, on the one arm where 661 runs at all.
///
/// The fallback's `ChangePlacement` (661, the method at 674-688) is **not** here
/// — [`give_service`] posts it, from [`GiveAdd::Moved`]'s folder — and Q941
/// measured that rather than assumed it: 661 sits outside the `trigger` test the
/// rest of the fallback's notifications sit behind, so the pin sends the three
/// viewer messages on a give's fallback exactly as it does on a create's, and
/// 1431 discards the boolean but not what 661 sends.
///
/// `originalFolder.IsNotZero()` is true on every path that reaches 661 on a
/// give, because 1398-1421 has just filled the folder in, so what the pin does
/// is tell the recipient to remove an item it never received and re-add one it
/// did — the recipient's inventory holding the copy in neither folder until the
/// bulk update lands. That quirk is reproduced, not fixed (`docs/found/Q625.md`
/// records the branch, `docs/found/Q941.md` the messages), and the module note
/// carries the same measurement.
#[derive(Debug)]
enum GiveAdd {
    /// 616's add took the copy where the caller named it, or 657's
    /// `originalFolder.IsNotZero()` did not hold and the fallback ran from a
    /// zero folder. Either way nothing tells the recipient where the item went.
    Stored,
    /// 658-662's fallback stored the copy in `folder` and 657 held, so 661 runs
    /// and the recipient is told. `folder` is the pin's `f`: 680 reads
    /// `f.Owner` and `f.ParentID` off it, 683 reads `f.Name`, and 682's element
    /// carries the folder id 658 wrote into the item.
    Moved { folder: InvFolder },
    /// Both stores failed, or the fallback found no folder to store in (650).
    Refused,
    /// 616's or 652's `AddItem` **threw** rather than answered. The connector
    /// catches nothing in 413-445 and rethrows at
    /// `XInventoryServicesConnector.cs` 847, `AddInventoryItem` carries no `try`
    /// around either call and 1431 carries none either, so the pin leaves
    /// `GiveInventoryItem` where the throw stands: before 625-650's fallback when
    /// it is 616's, and before 1433-1440's removal whichever it is. This is not
    /// [`GiveAdd::Refused`] read the other way. A false at 616 is the pin's own
    /// route into the fallback, and a throw there skips it; a false at 652 is
    /// 650's refused store, and a throw there leaves the method.
    AddThrew,
}
async fn add_inventory_item(copy: &mut GiveCopy, inventory: &InventoryClient) -> GiveAdd {
    let mut item = to_inv_item(copy);
    let attempted = !copy.folder.is_nil();
    if attempted {
        // 616's `AddItem`. A false is what sends the fallback below; a throw is
        // not, and nothing between here and 847's rethrow catches one.
        match inventory.add_item(&item).await {
            Ok(true) => return GiveAdd::Stored,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the store of given item {} threw: {error}; Scene.Inventory.cs 616's AddItem leaves the method and 625-650's fallback never runs",
                    copy.id
                );
                return GiveAdd::AddThrew;
            }
        }
    }
    // 625-650: the folder the first store was refused in.
    let mut found = None;
    if folder_type_defined(copy.asset_type as i8) {
        found = match inventory.folder_for_type(copy.owner, copy.asset_type).await {
            Ok(folder) => folder,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the folder-for-type read failed for {}: {error}",
                    copy.owner
                );
                None
            }
        };
    }
    let folder = match found {
        Some(folder) => folder,
        None => match inventory.root_folder(copy.owner).await {
            Ok(Some(root)) => root,
            Ok(None) => {
                tracing::warn!(
                    "ferroan-region: agent {} has no root folder, so item {} was not stored",
                    copy.owner,
                    copy.id
                );
                return GiveAdd::Refused;
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the root-folder read failed for {}: {error}",
                    copy.owner
                );
                return GiveAdd::Refused;
            }
        },
    };
    copy.folder = folder.id;
    item.folder = folder.id;
    // 652, the fallback's own store. A throw here escapes `AddInventoryItem` the
    // way 616's does, and 1431 carries no `try` to catch it.
    match inventory.add_item(&item).await {
        Ok(true) => {
            if attempted {
                GiveAdd::Moved { folder }
            } else {
                // 657's `originalFolder.IsNotZero()` is false: the caller named no
                // folder for 661 to tell the recipient was wrong about.
                GiveAdd::Stored
            }
        }
        Ok(false) => GiveAdd::Refused,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the fallback store of given item {} threw: {error}; Scene.Inventory.cs 652's AddItem leaves the method and 1433-1440's removal never runs",
                copy.id
            );
            GiveAdd::AddThrew
        }
    }
}

/// The stored row `AddItem` posts (616): every field the connector writes, with
/// the copy's cleared group and sale values and 1267's experience link, which
/// the copy carries off the sender's item and none of 1424-1427 clears.
pub fn to_inv_item(copy: &GiveCopy) -> InvItem {
    InvItem {
        id: copy.id,
        asset_id: copy.asset_id,
        folder: copy.folder,
        name: copy.name.clone(),
        description: copy.description.clone(),
        asset_type: copy.asset_type,
        inv_type: copy.inv_type,
        current_permissions: copy.current_permissions,
        next_permissions: copy.next_permissions,
        everyone_permissions: copy.everyone_permissions,
        base_permissions: copy.base_permissions,
        group_permissions: copy.group_permissions,
        flags: copy.flags,
        creator_id: copy.creator_id.clone(),
        creator_data: copy.creator_data.clone(),
        owner: copy.owner,
        group_id: copy.group_id,
        group_owned: copy.group_owned,
        sale_price: copy.sale_price,
        sale_type: i32::from(copy.sale_type),
        creation_date: copy.creation_date,
        experience_id: copy.experience_id,
    }
}

/// `(int)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds`
/// (`InventoryItemBase.cs` 391), the second the copy was built at.
fn unix_seconds() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::AtomicU32;
    use std::sync::{Arc, Mutex};

    use ferroan_scene::inventory_transfer::{FolderTarget, GiveOutcome, REFUSE_NO_FOLDER_GIVE};
    use ferroan_scene::{AvatarLook, DeleteRights, Presence, TerrainFrame, ViewerLink};
    use ferroan_types::PERM_TRANSFER;
    use uuid::Uuid;

    use super::{
        FolderCopy, FolderResult, InventoryClient, MAX_GIVE_FOLDERS, MAX_GIVE_ITEMS,
        REGION_GIVE_FOLDERS, REGION_GIVE_ITEMS, REGION_GIVE_WALK_FOLDERS, REGION_GIVE_WALK_ITEMS,
        give_folder_service, give_service, walk_copies,
    };

    const SENDER: Uuid = Uuid::from_u128(1);
    const RECIPIENT: Uuid = Uuid::from_u128(2);
    const CREATOR: Uuid = Uuid::from_u128(4);
    const ITEM: Uuid = Uuid::from_u128(0x40);
    const ASSET: Uuid = Uuid::from_u128(0x41);
    const OBJECT_FOLDER: Uuid = Uuid::from_u128(0x10);
    const ROOT_FOLDER: Uuid = Uuid::from_u128(0x12);
    /// Q626's folder tree: the folder the bucket names, the child below it, a
    /// sibling the denied-child test hangs off the top, and the items each
    /// holds.
    const GIVEN_FOLDER: Uuid = Uuid::from_u128(0x626_0080);
    const CHILD_FOLDER: Uuid = Uuid::from_u128(0x626_0081);
    const SIBLING_FOLDER: Uuid = Uuid::from_u128(0x626_0087);
    const ITEM_A: Uuid = Uuid::from_u128(0x626_0082);
    const ITEM_C: Uuid = Uuid::from_u128(0x626_0083);
    /// The item the bucket does not name at the top: the pin's `ids.Remove`
    /// filter (1567) skips it, and the test that serves it fails if the filter
    /// ever stops.
    const ITEM_X: Uuid = Uuid::from_u128(0x626_0086);
    /// The walk tests' served ids: the child folder below a copy, the items it
    /// and its siblings hold, and the fixed root id the ceiling test's copy
    /// walks from. The production-ceiling test's seven children start at
    /// `0x626_0090` and its rows at `0x626_1000`, clear of every one.
    const NESTED_FOLDER: Uuid = Uuid::from_u128(0x626_0088);
    const ITEM_D: Uuid = Uuid::from_u128(0x626_0084);
    const ITEM_E: Uuid = Uuid::from_u128(0x626_0085);
    const ROOT_COPY: Uuid = Uuid::from_u128(0x626_0089);
    /// The round-two tests' ids: the walk ceiling test's wide root and its two
    /// extra children, and the give-ceiling test's two-folder chain. Clear of
    /// every id above and of the production test's computed
    /// `0x626_0090`-`0x626_0096`.
    const WIDE_CHILD_1: Uuid = Uuid::from_u128(0x626_0097);
    const WIDE_CHILD_2: Uuid = Uuid::from_u128(0x626_0098);
    const WIDE_COPY: Uuid = Uuid::from_u128(0x626_0099);
    const CHAIN_1: Uuid = Uuid::from_u128(0x626_009a);
    const CHAIN_2: Uuid = Uuid::from_u128(0x626_009b);
    const CHAIN_3: Uuid = Uuid::from_u128(0x626_009c);
    /// The rich walk row's own ids and masks: every one differs from every
    /// other mapped field's value, so a mapping that swaps, drops or leaves
    /// unmasked a field reads back wrong in the packet. Clear of the
    /// production test's computed `0x626_0090`-`0x626_0096` and its rows at
    /// `0x626_1000`.
    const RICH_ASSET: Uuid = Uuid::from_u128(0x626_00a0);
    const RICH_CREATOR: Uuid = Uuid::from_u128(0x626_00a1);
    const RICH_FOLDER: Uuid = Uuid::from_u128(0x626_00a2);
    const RICH_GROUP: Uuid = Uuid::from_u128(0x626_00a3);
    const RICH_BASE: u32 = 0x0008_a000;
    const RICH_EVERYONE: u32 = 0x0001_0000;
    const RICH_GROUP_MASK: u32 = 0x0002_0000;
    const RICH_NEXT: u32 = 0x0000_8000;
    /// `Mask.AllEffective`, the fixture's `FullPerm`.
    const FULL: u32 = 0x0009_e000;
    /// The fixture's `NoCopy`: `Mask.Move | Modify | Transfer | Export`, and so
    /// no `Copy`.
    const NO_COPY: u32 = 0x0009_6000;
    /// The fixture's `ItemNext` default: `Mask.Move | Mask.Transfer`, which is
    /// what `tools/give-oracle/Program.cs` 81 sets. Not `Mask.Copy` — that is the
    /// `0x0000_8000` bit `FULL` has over `NO_COPY`, and `NEXT` does not carry it.
    /// `the_next_permissions_constant_is_the_recording_s_default` below reads both
    /// members back out of the fixture rather than taking this comment's word.
    const NEXT: u32 = 0x0008_2000;

    /// One mock inventory service. Every request body is recorded in order and
    /// every reply is a string the test chose, so the assertion is on the order
    /// the worker made the calls and on what it posted back.
    #[derive(Clone)]
    struct MockGive {
        item: Arc<Mutex<Option<String>>>,
        typed: Arc<Mutex<Option<String>>>,
        root: Arc<Mutex<Option<String>>>,
        /// The `ADDITEM` answers, consumed in order. Empty means every one
        /// answers true.
        adds: Arc<Mutex<Vec<bool>>>,
        /// How many `ADDITEM` calls the service has answered, which is the
        /// ordinal `fail_adds` names.
        adds_seen: Arc<Mutex<usize>>,
        /// The `ADDITEM` ordinals that answer a transport failure instead of a
        /// result — the connector's uncaught throw, which `AddInventoryItem`
        /// carries no `try` around at either 616 or 652. A failure is a status
        /// and not an answer, so it sits beside `adds` and not inside it: 616's
        /// false is the pin's own route into 625-650's fallback and a throw
        /// there skips it, while a throw at 652 leaves the method. The
        /// ordinals count `ADDITEM` posts from zero.
        fail_adds: Arc<Mutex<Vec<usize>>>,
        recorded: Arc<Mutex<Vec<String>>>,
        /// Q626's folder state. The `GETFOLDER` answers by folder id; a folder
        /// the map lacks answers `RESULT False`, the null the connector folds a
        /// refusal into (630-650). The `GETFOLDERCONTENT` answers by folder id;
        /// a folder the map lacks answers the empty collection, which is what
        /// the walk's reads of the fresh copies fall to. The `GETITEM` answers
        /// by item id; an item the map lacks falls back to `item`.
        folders: Arc<Mutex<HashMap<Uuid, String>>>,
        contents: Arc<Mutex<HashMap<Uuid, String>>>,
        items: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The folder ids whose `GETFOLDERCONTENT` answers a transport failure
        /// instead — the connector's caught exception, which answers the empty
        /// collection and lets the give go on (233-238).
        content_errors: Arc<Mutex<Vec<Uuid>>>,
        /// When set, every `ADDFOLDER` answers a transport failure — the pin's
        /// uncaught throw (344-358), which halts the job.
        fail_folder_adds: Arc<Mutex<bool>>,
        /// When set, every folder an `ADDFOLDER` stores is registered in
        /// `contents` under this reply — the walk's read of a fresh copy, whose
        /// id the test cannot know beforehand.
        adds_serve: Arc<Mutex<Option<String>>>,
    }

    impl MockGive {
        fn new() -> Self {
            Self {
                item: Arc::new(Mutex::new(None)),
                typed: Arc::new(Mutex::new(None)),
                root: Arc::new(Mutex::new(None)),
                adds: Arc::new(Mutex::new(Vec::new())),
                adds_seen: Arc::new(Mutex::new(0)),
                fail_adds: Arc::new(Mutex::new(Vec::new())),
                recorded: Arc::new(Mutex::new(Vec::new())),
                folders: Arc::new(Mutex::new(HashMap::new())),
                contents: Arc::new(Mutex::new(HashMap::new())),
                items: Arc::new(Mutex::new(HashMap::new())),
                content_errors: Arc::new(Mutex::new(Vec::new())),
                fail_folder_adds: Arc::new(Mutex::new(false)),
                adds_serve: Arc::new(Mutex::new(None)),
            }
        }
        fn methods(&self) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter_map(|body| body.split('&').next().map(str::to_owned))
                .collect()
        }
    }

    fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        cell.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// The three permission constants above are the fixture's own values, and the
    /// fixture records every `Mask` member the assembly the oracle builds against
    /// declares — 19 of them, as decimal strings — so each is checked against the
    /// recording rather than against a literal that could only agree with itself.
    /// A constant that drifts from what the pin sets fails here, and so does the
    /// `ItemNext` comment: it names `Mask.Move | Mask.Transfer`, and the last two
    /// assertions are the difference between that and `Mask.Move | Mask.Copy`.
    #[test]
    fn the_next_permissions_constant_is_the_recording_s_default() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
                .expect("the give fixture parses");
        let masks = fixture["enums"]["permissionMask"]
            .as_object()
            .expect("the recording carries the permission mask the oracle builds against");
        let member = |name: &str| -> u32 {
            let raw = masks[name]
                .as_str()
                .unwrap_or_else(|| panic!("the recording gives {name} as a decimal string"));
            raw.parse::<u32>()
                .unwrap_or_else(|_| panic!("the recorded {name} is not a u32: {raw}"))
        };
        let (move_, transfer, copy) = (member("Move"), member("Transfer"), member("Copy"));
        assert_eq!(NEXT, move_ | transfer, "the fixture's `ItemNext` default");
        assert_eq!(FULL, member("AllEffective"), "the fixture's `FullPerm`");
        assert_eq!(
            NO_COPY,
            move_ | member("Modify") | transfer | member("Export"),
            "the fixture's `NoCopy`"
        );
        // The bit `FULL` has over `NO_COPY` is `Copy`'s, and `NEXT` does not
        // carry it, which is what makes `Move | Copy` a different value.
        assert_eq!(FULL & !NO_COPY, copy, "the bit `FULL` has over `NO_COPY`");
        assert_eq!(NEXT & copy, 0, "`NEXT` carries no `Copy`");
        assert_ne!(
            NEXT,
            move_ | copy,
            "`Move | Copy` is not what the fixture sets"
        );
    }

    /// `EncodeItem` (`XInventoryInConnector.cs` 736-770), whose dictionary
    /// `ServerUtils.BuildXmlResponse` serialises, as `take_drive`'s and
    /// `rez_drive`'s mocks write it.
    fn item_reply(current: u32) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><item type="List"><AssetID>{ASSET}</AssetID><AssetType>6</AssetType><BasePermissions>{FULL}</BasePermissions><CreationDate>1700000000</CreationDate><ExperienceID>00000000-0000-0000-0000-000000000000</ExperienceID><CreatorId>{CREATOR}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{current}</CurrentPermissions><Description>a description</Description><EveryOnePermissions>0</EveryOnePermissions><Flags>0</Flags><Folder>{OBJECT_FOLDER}</Folder><GroupID>00000000-0000-0000-0000-000000000000</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>0</GroupPermissions><ID>{ITEM}</ID><InvType>6</InvType><Name>Given Item</Name><NextPermissions>{NEXT}</NextPermissions><Owner>{SENDER}</Owner><SalePrice>0</SalePrice><SaleType>0</SaleType></item></ServerResponse>"#
        )
    }

    fn folder_reply(id: Uuid) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List"><ParentID>00000000-0000-0000-0000-000000000000</ParentID><Type>6</Type><Version>1</Version><Name>fixture</Name><Owner>{RECIPIENT}</Owner><ID>{id}</ID></folder></ServerResponse>"#
        )
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// The `KEY=VALUE` pair of a form body, the way `iar_drive`'s mock reads
    /// them. The `GET*` bodies ride unencoded and the `ADD*` bodies URL-encoded
    /// (`build_query_string`), and every value the folder tests parse — the
    /// uuids — is the same text either way.
    fn form_field(body: &str, key: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    fn form_uuid(body: &str, key: &str) -> Uuid {
        Uuid::parse_str(&form_field(body, key))
            .unwrap_or_else(|_| panic!("the recorded {key} is a uuid: {body}"))
    }

    /// The `GETFOLDER` answer for one folder: the `InventoryFolderBase` fields
    /// `build_folder` reads.
    fn getfolder_reply(
        id: Uuid,
        parent: Uuid,
        type_code: i32,
        version: i32,
        name: &str,
        owner: Uuid,
    ) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List">{}</folder></ServerResponse>"#,
            folder_row(id, parent, type_code, version, name, owner)
        )
    }

    /// One folder row — a `GETFOLDER` answer's `folder` map, or a
    /// `GETFOLDERCONTENT` answer's `folder_i` child.
    fn folder_row(
        id: Uuid,
        parent: Uuid,
        type_code: i32,
        version: i32,
        name: &str,
        owner: Uuid,
    ) -> String {
        format!(
            "<ParentID>{parent}</ParentID><Type>{type_code}</Type><Version>{version}</Version><Name>{name}</Name><Owner>{owner}</Owner><ID>{id}</ID>"
        )
    }

    /// One item row — the fields `build_item` reads that the give acts on: the
    /// id, the name, the owner the pin checks at 1270-1296 and the permissions
    /// the transfer check (389) and the no-copy removal read. Serves as both a
    /// `GETITEM` answer's `item` map and a `GETFOLDERCONTENT` answer's
    /// `item_i` child.
    fn item_row(id: Uuid, name: &str, current: u32) -> String {
        item_row_typed(id, name, current, 6, 6)
    }

    /// The row with its two type fields spelled out, so a walk test can serve
    /// a row whose asset type and inventory type differ and read the block's
    /// two fields back the wrong way round if the mapping swaps them.
    fn item_row_typed(
        id: Uuid,
        name: &str,
        current: u32,
        asset_type: i32,
        inv_type: i32,
    ) -> String {
        format!(
            "<AssetID>{ASSET}</AssetID><AssetType>{asset_type}</AssetType><BasePermissions>{FULL}</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>{CREATOR}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{current}</CurrentPermissions><Description>a description</Description><EveryOnePermissions>0</EveryOnePermissions><Flags>0</Flags><Folder>{OBJECT_FOLDER}</Folder><GroupID>00000000-0000-0000-0000-000000000000</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>0</GroupPermissions><ID>{id}</ID><InvType>{inv_type}</InvType><Name>{name}</Name><NextPermissions>{NEXT}</NextPermissions><Owner>{SENDER}</Owner><SalePrice>0</SalePrice><SaleType>0</SaleType>"
        )
    }

    /// The walk test's rich row: every field `push_item` maps carries a value
    /// no other field could be confused with, and `Flags` — `0x0021_00ff` —
    /// sits outside the pin's `0x2000ff` wire mask (2821), so a swapped mask
    /// pair, a dropped field or an unmasked write reads back wrong in the
    /// packet the assertions below compare.
    fn item_row_rich(id: Uuid) -> String {
        format!(
            "<AssetID>{RICH_ASSET}</AssetID><AssetType>6</AssetType><BasePermissions>{RICH_BASE}</BasePermissions><CreationDate>1600000000</CreationDate><CreatorId>{RICH_CREATOR}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{FULL}</CurrentPermissions><Description>a rich description</Description><EveryOnePermissions>{RICH_EVERYONE}</EveryOnePermissions><Flags>2162943</Flags><Folder>{RICH_FOLDER}</Folder><GroupID>{RICH_GROUP}</GroupID><GroupOwned>True</GroupOwned><GroupPermissions>{RICH_GROUP_MASK}</GroupPermissions><ID>{id}</ID><InvType>8</InvType><Name>RichItem</Name><NextPermissions>{RICH_NEXT}</NextPermissions><Owner>{RECIPIENT}</Owner><SalePrice>137</SalePrice><SaleType>2</SaleType>"
        )
    }

    fn item_reply_for(id: Uuid, name: &str, current: u32) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{}</item></ServerResponse>"#,
            item_row(id, name, current)
        )
    }

    /// The `GETFOLDERCONTENT` answer: the rows in the reply's own order, which
    /// `content_rows` keeps — the `IndexMap` the parser fills in document order,
    /// so the item loop and the child pushes read the order the test wrote.
    fn content_reply(folders: &[String], items: &[String]) -> String {
        let mut out = String::from(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><FOLDERS type="List">"#,
        );
        for (index, row) in folders.iter().enumerate() {
            out.push_str(&format!(
                r#"<folder_{index} type="List">{row}</folder_{index}>"#
            ));
        }
        out.push_str(r#"</FOLDERS><ITEMS type="List">"#);
        for (index, row) in items.iter().enumerate() {
            out.push_str(&format!(
                r#"<item_{index} type="List">{row}</item_{index}>"#
            ));
        }
        out.push_str("</ITEMS></ServerResponse>");
        out
    }

    /// The answer for a folder the test gave no collection: empty, which is
    /// what the walk's reads of the fresh copies fall to.
    fn empty_content() -> String {
        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><FOLDERS type="List"></FOLDERS><ITEMS type="List"></ITEMS></ServerResponse>"#.to_owned()
    }

    async fn mock_service(give: MockGive) -> (String, InventoryClient) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let inventory = {
            let give = give.clone();
            axum::routing::post(move |request: axum::extract::Request| {
                let give = give.clone();
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    lock(&give.recorded).push(body.clone());
                    let mut status = axum::http::StatusCode::OK;
                    let reply = if body.contains("METHOD=GETITEM") {
                        let id = form_uuid(&body, "ID");
                        lock(&give.items)
                            .get(&id)
                            .cloned()
                            .unwrap_or_else(|| lock(&give.item).clone().unwrap_or_default())
                    } else if body.contains("METHOD=GETFOLDERFORTYPE") {
                        lock(&give.typed).clone().unwrap_or_default()
                    } else if body.contains("METHOD=GETFOLDERCONTENT") {
                        let folder = form_uuid(&body, "FOLDER");
                        if lock(&give.content_errors).contains(&folder) {
                            status = axum::http::StatusCode::INTERNAL_SERVER_ERROR;
                            result_reply(false)
                        } else {
                            lock(&give.contents)
                                .get(&folder)
                                .cloned()
                                .unwrap_or_else(empty_content)
                        }
                    } else if body.contains("METHOD=GETFOLDER&") {
                        let folder = form_uuid(&body, "ID");
                        lock(&give.folders)
                            .get(&folder)
                            .cloned()
                            .unwrap_or_else(|| result_reply(false))
                    } else if body.contains("METHOD=GETROOTFOLDER") {
                        lock(&give.root).clone().unwrap_or_default()
                    } else if body.contains("METHOD=ADDITEM") {
                        let ordinal = {
                            let mut seen = lock(&give.adds_seen);
                            *seen += 1;
                            *seen - 1
                        };
                        let mut adds = lock(&give.adds);
                        let success = if adds.is_empty() {
                            true
                        } else {
                            adds.remove(0)
                        };
                        if lock(&give.fail_adds).contains(&ordinal) {
                            status = axum::http::StatusCode::INTERNAL_SERVER_ERROR;
                        }
                        result_reply(success)
                    } else if body.contains("METHOD=ADDFOLDER") {
                        if *lock(&give.fail_folder_adds) {
                            status = axum::http::StatusCode::INTERNAL_SERVER_ERROR;
                        } else if let Some(reply) = lock(&give.adds_serve).clone() {
                            // The walk's copy read: register the fresh folder's
                            // id under the reply, which the test could not know
                            // when it set this up. An existing entry stands.
                            let id = form_uuid(&body, "ID");
                            let mut contents = lock(&give.contents);
                            contents.entry(id).or_insert_with(|| reply);
                        }
                        result_reply(true)
                    } else {
                        result_reply(true)
                    };
                    (status, reply)
                }
            })
        };
        let app = axum::Router::new().route("/xinventory", inventory);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let client = InventoryClient::new(&base, http).unwrap();
        (base, client)
    }

    /// A plain give: read the sender's item, resolve the recipient's folder of
    /// the asset type, store the copy. The copy's owner is the recipient and
    /// its masks are the propagated ones the scene's replay compares.
    #[tokio::test]
    async fn a_plain_give_reads_resolves_and_stores_the_copy() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(FULL));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM"
            ],
            "the pin's order: the read, the folder, the store"
        );
        let stored = lock(&give.recorded)
            .iter()
            .find(|body| body.contains("METHOD=ADDITEM"))
            .cloned()
            .expect("the store");
        assert!(
            stored.contains(&format!("Owner={RECIPIENT}")),
            "the copy belongs to the recipient: {stored}"
        );
        assert!(
            stored.contains(&format!("Folder={OBJECT_FOLDER}")),
            "the copy lands in the type's folder: {stored}"
        );
        assert!(
            !stored.contains(&format!("ID={ITEM}")),
            "the stored id is the new one, not the source's: {stored}"
        );
        let GiveOutcome::Given(copy) = outcome else {
            panic!("a plain give stores a copy");
        };
        assert_eq!(copy.owner, RECIPIENT);
        assert_eq!(copy.folder, OBJECT_FOLDER);
        assert_eq!(copy.asset_id, ASSET);
        assert_eq!(copy.name, "Given Item");
        assert_eq!(copy.current_permissions, 532480);
        assert_eq!(copy.base_permissions, 532481);
        assert_eq!(copy.flags, 256);
        assert!(copy.group_id.is_nil() && !copy.group_owned);
        assert_eq!(copy.sale_price, 0);
        assert_eq!(copy.sale_type, 0);
    }

    /// A no-copy source is removed after the copy is stored, by the sender's
    /// own principal, and kept when permissions are bypassed.
    #[tokio::test]
    async fn a_no_copy_source_is_removed_after_the_store() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(NO_COPY));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert!(
            matches!(outcome, GiveOutcome::Given(_)),
            "the copy is still given"
        );
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=DELETEITEMS"
            ],
            "the removal follows the store"
        );
        let delete = lock(&give.recorded)
            .iter()
            .find(|body| body.contains("METHOD=DELETEITEMS"))
            .cloned()
            .expect("the removal");
        assert!(delete.contains(&format!("PRINCIPAL={SENDER}")), "{delete}");
        assert!(delete.contains(&format!("ITEMS[]={ITEM}")), "{delete}");

        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(NO_COPY));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let _ = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            true,
        )
        .await;
        assert!(
            !give.methods().contains(&"METHOD=DELETEITEMS".to_owned()),
            "a bypass keeps the source"
        );
    }

    /// A missing item is the pin's null: the connector answers null and the
    /// sender is told the item was not found. No folder is read and nothing is
    /// stored.
    #[tokio::test]
    async fn a_missing_item_is_refused_without_another_call() {
        let give = MockGive::new();
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert_eq!(give.methods(), ["METHOD=GETITEM"]);
        let GiveOutcome::Refused(text) = &outcome else {
            panic!("the scene's own text: {outcome:?}");
        };
        assert_eq!(
            text,
            "Item not found: 00000000-0000-0000-0000-000000000040."
        );
    }

    /// A folder of the asset type the service does not have falls through to
    /// the recipient's root folder, and the copy lands there.
    #[tokio::test]
    async fn the_root_folder_takes_what_the_type_has_not() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDITEM"
            ]
        );
        let GiveOutcome::Given(copy) = outcome else {
            panic!("the root folder still gives");
        };
        assert_eq!(copy.folder, ROOT_FOLDER);
    }

    /// Neither lookup finds a folder: the scene's refusal, and no store.
    #[tokio::test]
    async fn no_folder_anywhere_is_the_scenes_refusal() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(FULL));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETROOTFOLDER"
            ]
        );
        let GiveOutcome::Refused(text) = &outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(text, "Can't find a folder to add the item to.");
    }

    /// A store the service refuses falls back to the type's folder and stores
    /// again, and the answer is still a copy: the pin discards
    /// `AddInventoryItem`'s boolean (1431).
    #[tokio::test]
    async fn a_refused_store_falls_back_and_still_gives() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(FULL));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        *lock(&give.adds) = vec![false, true];
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM"
            ],
            "the fallback resolves the folder again and stores again"
        );
        assert!(matches!(outcome, GiveOutcome::Given(_)), "{outcome:?}");
    }

    /// A store the service refuses twice still removes a no-copy source. The
    /// pin discards `AddInventoryItem`'s boolean at 1431 and then runs the
    /// removal at 1433-1440 whatever the store answered, so gating the removal
    /// on a successful store would diverge from it and would keep an item the
    /// pin destroys. `fixtures/give/cases.json` now carries the combination as
    /// `folder-add-fails-no-copy` (TB341), which records the pin deleting the
    /// source over a store that refused twice; this test drives the same
    /// combination through the worker's own HTTP path.
    #[tokio::test]
    async fn a_refused_store_still_removes_a_no_copy_source() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(NO_COPY));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        *lock(&give.adds) = vec![false, false];
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=DELETEITEMS"
            ],
            "the removal runs after both refused stores"
        );
        assert!(matches!(outcome, GiveOutcome::Given(_)), "{outcome:?}");
        let delete = lock(&give.recorded)
            .iter()
            .find(|body| body.contains("METHOD=DELETEITEMS"))
            .cloned()
            .expect("the removal");
        assert!(delete.contains(&format!("PRINCIPAL={SENDER}")), "{delete}");
        assert!(delete.contains(&format!("ITEMS[]={ITEM}")), "{delete}");
    }

    /// Q771 FIX 2 on the offer path, from the worker's side: 616's add
    /// **threw**, so `AddInventoryItem` left the method before 625-650's
    /// fallback and 1431's throw left `GiveInventoryItem` before 1433-1440's
    /// removal. The pin's connector catches nothing in 413-445 and rethrows at
    /// 847, and neither the add nor 1431 carries a `try`.
    ///
    /// Before the round the add folded the error into a false, which is 616's
    /// own route into the fallback, and the give's tail answered `Given` because
    /// 1431 discards the boolean alike — so the offer continued to a copy the
    /// service never stored. A no-copy source is the control: absent the throw
    /// the removal at 1433-1440 would run, as
    /// `a_refused_store_still_removes_a_no_copy_source` holds over two refused
    /// stores, so its absence here is the throw and not a copyable row. What the
    /// frame does with the answer — the job spends itself and posts nothing to
    /// either viewer — is the scene's own test over [`TerrainFrame::give_done`].
    #[tokio::test]
    async fn an_admitted_offer_whose_add_threw_is_answered_and_not_given() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(NO_COPY));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        *lock(&give.fail_adds) = vec![0];
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert!(
            matches!(outcome, GiveOutcome::AddThrew),
            "1431's throw leaves the method and the job answers with it, got {outcome:?}"
        );
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM"
            ],
            "1217's read, 1398-1421's folder and 616's add that threw: no second lookup opens the fallback, no add at 652, and no DELETEITEMS at 1433-1440"
        );
    }

    /// Q771's second store: 616 answered a **false** — the pin's own route into
    /// 625-650's fallback — and 652's add **threw**. The fallback resolved the
    /// folder and asked again, and that second store is the one whose throw
    /// leaves `AddInventoryItem` and with it `GiveInventoryItem` at 1431, so
    /// 1433-1440's removal never runs.
    ///
    /// The route is a false at 616 and not a nil folder, which is what the pin
    /// makes of it: 1398's `itemCopy.Folder.IsZero()` fills the folder before
    /// 1431 calls `AddInventoryItem`, so 616's `IsNotZero()` guard holds on
    /// every give and the first add is never skipped. A nil folder is therefore
    /// not a door into 652, and the round's notice-attachment case — which
    /// carries 15b's bucket — cannot reach it either. `Scene.Inventory.cs` 616,
    /// 625-650 and 652.
    #[tokio::test]
    async fn a_give_whose_fallback_store_threw_reports_nothing_and_removes_nothing() {
        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(NO_COPY));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        *lock(&give.adds) = vec![false];
        *lock(&give.fail_adds) = vec![1];
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        assert!(
            matches!(outcome, GiveOutcome::AddThrew),
            "652's throw leaves the method the same way, got {outcome:?}"
        );
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM"
            ],
            "1217's read, 1398-1421's folder, 616's refused store, the fallback's own lookup and 652's add that threw; no DELETEITEMS at 1433-1440"
        );
    }

    /// Q941 FIX 1: a give's fallback tells the seated recipient where the copy
    /// landed, and the no-copy source is still removed after it. 661 is inside
    /// the shared add 1431 called and outside its `trigger` test, so the pin
    /// posts the three ahead of the 1433-1440 removal; this drives the same
    /// road through the worker's own HTTP path. The service log witnesses the
    /// order: 680's parent read — the `GETFOLDER` — rides between the second
    /// `ADDITEM` and the `DELETEITEMS`, so the trio posts where 661 does and
    /// not after the offer continued. What only this case can say is that the
    /// give road posts the trio to the recipient the copy belongs to at all,
    /// with the seat's own session and not a nil; the elements' bytes are
    /// `placement.rs`'s own tests, and the unseated cases above keep the
    /// closed 677 gate's `methods()` honest.
    #[tokio::test]
    async fn a_refused_give_add_tells_the_recipient_where_it_landed() {
        use ferroan_scene::AvatarPacket;

        let give = MockGive::new();
        *lock(&give.item) = Some(item_reply(NO_COPY));
        *lock(&give.typed) = Some(folder_reply(OBJECT_FOLDER));
        *lock(&give.adds) = vec![false, true];
        let (_base, client) = mock_service(give.clone()).await;

        // The construction is the take witness's: the sink the region installs
        // at startup goes in before the attach, the seat is built with
        // `new_feed_for` so its session is not nil, and the attach's own
        // announce is not the subject. The recipient is the copy's owner, so
        // 676's presence read and the sink's addressee are one agent.
        let session = Uuid::from_u128(0x941);
        let frame = TerrainFrame::start_without_map().unwrap();
        let elements: Arc<Mutex<Vec<(Uuid, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&elements);
        frame
            .set_give_sender(Arc::new(move |to, bytes| {
                sink.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((to, String::from_utf8_lossy(bytes).into_owned()));
            }))
            .unwrap()
            .wait()
            .await
            .unwrap();
        let feed = frame.new_feed_for(session);
        frame
            .attach(
                RECIPIENT,
                ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(AtomicBool::new(false)),
                    circuit_open: Arc::new(AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Rita".into(),
                        last_name: "Receiver".into(),
                        title: String::new(),
                        visual_params: vec![1],
                        texture: vec![2],
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                    rights: DeleteRights::default(),
                    god: ferroan_scene::GodController::default(),
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let _ = feed.take_avatar_packets(usize::MAX);

        let outcome = give_service(
            &frame,
            ITEM,
            SENDER,
            RECIPIENT,
            Uuid::nil(),
            &client,
            true,
            false,
        )
        .await;
        // The barrier over the frame's one channel: every post the give made has
        // been applied when this answers, so what is read below is the whole
        // delivery and not its first half.
        frame.frames().unwrap().wait().await.unwrap();

        assert_eq!(
            give.methods(),
            [
                "METHOD=GETITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDER",
                "METHOD=DELETEITEMS"
            ],
            "the fallback store, then 680's parent read, then the removal: the trio rides between the add 1431 made and the removal 1433-1440 runs"
        );
        assert!(matches!(outcome, GiveOutcome::Given(_)), "{outcome:?}");

        let recorded = elements
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(
            recorded.len(),
            2,
            "681's removal and 682's bulk update, and no third element: {recorded:?}"
        );
        assert_eq!(
            recorded[0].0, RECIPIENT,
            "681's element is the recipient's own"
        );
        assert_eq!(
            recorded[1].0, RECIPIENT,
            "682's element is the recipient's own"
        );
        let (removal, bulk) = (&recorded[0].1, &recorded[1].1);
        assert!(
            removal.contains("<string>RemoveInventoryItem</string>"),
            "the first element is 13575's removal and not the bulk: {removal}"
        );
        assert!(
            removal.contains(&format!("<key>SessionID</key><uuid>{session}</uuid>")),
            "13574's SessionID is the seated feed's own and not a nil: {removal}"
        );
        assert!(
            bulk.contains("<string>BulkUpdateInventory</string>"),
            "the second element is 13618's bulk update: {bulk}"
        );
        assert!(
            bulk.contains(&format!("<key>FolderID</key><uuid>{OBJECT_FOLDER}</uuid>")),
            "682's element carries the folder the fallback resolved: {bulk}"
        );
        // The id the element must carry is read back off what the service was
        // asked, not off the notice: the copy the fallback stored, and not the
        // source the sender gave.
        let stored = lock(&give.recorded)
            .iter()
            .rfind(|body| body.contains("METHOD=ADDITEM"))
            .cloned()
            .expect("the fallback store");
        let stored_id = form_uuid(&stored, "ID");
        assert!(
            bulk.contains(&format!("<key>ItemID</key><uuid>{stored_id}</uuid>")),
            "682's element carries the one item the fallback stored: {bulk}"
        );
        assert!(
            !bulk.contains(&ITEM.to_string()) && !removal.contains(&ITEM.to_string()),
            "neither element names the source item the sender gave: {removal} {bulk}"
        );

        let packets = feed.take_avatar_packets(usize::MAX);
        assert_eq!(
            packets.len(),
            1,
            "686's alert is the only packet on the recipient's feed — the give's own answer rides `give_done`, which this test does not call: {packets:?}"
        );
        let AvatarPacket::AgentAlertModal(alert, modal) = &packets[0] else {
            panic!("686's alert is the packet on the recipient's feed: {packets:?}");
        };
        assert!(!modal, "686 passes `false`, as 3232's modal caller does");
        assert_eq!(
            alert.as_str(),
            "The item was placed in folder fixture",
            "683-685's sentence over the fallback folder's name, with no parent clause: the nil parent 680 read folds to the null the sentence skips"
        );
    }

    /// A frame with no seat: the presence gate at 211 answers false and the
    /// walk's packets stay empty, so the folder runs read the service calls
    /// alone.
    fn bare_frame() -> TerrainFrame {
        TerrainFrame::start_without_map().unwrap()
    }

    /// A frame with the given agent attached and logged in — the presence the
    /// walk's gate answers true for.
    async fn seated_frame(agent: Uuid) -> TerrainFrame {
        let frame = TerrainFrame::start_without_map().unwrap();
        frame
            .attach(
                agent,
                ViewerLink {
                    feed: frame.new_feed(),
                    seeds_sent: Arc::new(AtomicBool::new(false)),
                    circuit_open: Arc::new(AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Rita".into(),
                        last_name: "Receiver".into(),
                        title: String::new(),
                        visual_params: vec![1],
                        texture: vec![2],
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                    rights: DeleteRights::default(),
                    god: ferroan_scene::GodController::default(),
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = Presence {
            position: [96.0, 96.0, 20.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(agent, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// One refusal counter's value from a metrics snapshot, the way the
    /// inventory client's row-cap test reads it.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// One recorded case, read back out of the fixture the give drive's tests
    /// compare against, as `the_next_permissions_constant_is_the_recording_s_default`
    /// reads the fixture's enums.
    fn recorded_case(name: &str) -> serde_json::Value {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
                .expect("the give fixture parses");
        fixture["cases"]
            .as_array()
            .expect("the fixture carries a cases array")
            .iter()
            .find(|case| case["input"]["name"].as_str() == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("the fixture carries no case named {name}"))
    }

    /// The recording's own `calls` array for one case, narrowed to the service
    /// methods the give drive makes and mapped to the mock's wire names. The
    /// pin's viewer-side sends (`bulkUpdate`, `bulkUpdateFolder`,
    /// `recipientMessage`) and the walk's reads behind them answer through the
    /// frame, not the mock service, so everything from the first viewer-side
    /// send onward is dropped. A name outside the map fails the test rather
    /// than slipping past the comparison.
    fn recorded_service_calls(case: &serde_json::Value) -> Vec<String> {
        let name = case["input"]["name"]
            .as_str()
            .expect("the case names itself");
        let calls = case["expected"]["calls"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: the case carries no calls"));
        let mut out = Vec::new();
        for call in calls {
            let call = call
                .as_str()
                .unwrap_or_else(|| panic!("{name}: a recorded call is not text"));
            let method = match call {
                "getFolder" => "METHOD=GETFOLDER",
                "rootFolder" => "METHOD=GETROOTFOLDER",
                "addFolder" => "METHOD=ADDFOLDER",
                "getFolderContent" => "METHOD=GETFOLDERCONTENT",
                "getItem" => "METHOD=GETITEM",
                "addItem" => "METHOD=ADDITEM",
                "deleteItems" => "METHOD=DELETEITEMS",
                "bulkUpdate" | "bulkUpdateFolder" | "recipientMessage" => break,
                other => {
                    panic!("{name}: the recording carries a call the map does not know: {other}")
                }
            };
            out.push(method.to_owned());
        }
        out
    }

    /// One id the recording carries as text.
    fn recorded_id(json: &serde_json::Value) -> Uuid {
        Uuid::parse_str(json.as_str().expect("the fixture carries an id as text"))
            .unwrap_or_else(|_| panic!("the fixture's id does not parse: {json}"))
    }

    /// The two ceiling tests read the process-global refusal counters and must
    /// not interleave; the IAR drive's ceiling tests take the same shape of
    /// lock.
    static WALK_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn folder_target(folder_id: Uuid, ids: &[Uuid]) -> FolderTarget {
        FolderTarget {
            folder_id,
            ids: ids.iter().copied().collect(),
        }
    }

    /// Q626's plain tree: the module names the folder and one of its items, and
    /// the give copies the folder and its child, gives the named top item and
    /// the child's item — the recursion's are not filtered (1508-1514) — and
    /// skips the top's unnamed one (1567). The order is the pin's: read, root,
    /// store, content, the item, then the child's own read-store-content-item.
    #[tokio::test]
    async fn a_folder_give_copies_the_tree_and_filters_only_the_top_items() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.folders).insert(
            CHILD_FOLDER,
            getfolder_reply(CHILD_FOLDER, GIVEN_FOLDER, 6, 3, "ChildFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[folder_row(
                    CHILD_FOLDER,
                    GIVEN_FOLDER,
                    6,
                    3,
                    "ChildFolder",
                    SENDER,
                )],
                &[
                    item_row(ITEM_A, "ItemA", FULL),
                    item_row(ITEM_X, "ItemX", FULL),
                ],
            ),
        );
        lock(&give.contents).insert(
            CHILD_FOLDER,
            content_reply(&[], &[item_row(ITEM_C, "ItemC", FULL)]),
        );
        lock(&give.items).insert(ITEM_A, item_reply_for(ITEM_A, "ItemA", FULL));
        lock(&give.items).insert(ITEM_C, item_reply_for(ITEM_C, "ItemC", FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER, ITEM_A]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=ADDITEM",
            ],
            "the pin's order: read, root, store, content, the named item, the child's own run"
        );
        let FolderResult::Given(given) = outcome else {
            panic!("the tree is given: {outcome:?}");
        };
        assert!(given.alerts.is_empty(), "every item the set named went");
        assert_eq!(given.folder.name, "GivenFolder");
        assert_eq!(
            given.folder.version, 1,
            "the copy keeps the folder's own version (1559)"
        );
        assert_eq!(given.folder.type_, 6);
        assert_eq!(
            given.folder.parent, ROOT_FOLDER,
            "the module passes UUID.Zero (200), so the copy lands under the recipient's root"
        );
        assert!(
            given.packets.is_empty(),
            "no recipient in the region, no walk"
        );

        let recorded = lock(&give.recorded).clone();
        let folder_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDFOLDER"))
            .collect();
        assert_eq!(folder_adds.len(), 2, "one copy per folder of the tree");
        let top_copy = form_uuid(folder_adds[0], "ID");
        assert_ne!(top_copy, GIVEN_FOLDER, "the copy's id is new (1557)");
        assert_eq!(form_uuid(folder_adds[0], "ParentID"), ROOT_FOLDER);
        assert_eq!(
            form_uuid(folder_adds[0], "Owner"),
            RECIPIENT,
            "the copy belongs to the recipient"
        );
        assert_eq!(form_field(folder_adds[0], "Name"), "GivenFolder");
        let child_copy = form_uuid(folder_adds[1], "ID");
        assert_eq!(
            form_uuid(folder_adds[1], "ParentID"),
            top_copy,
            "the child copy hangs under the top copy, not the sender's child"
        );
        assert_eq!(form_field(folder_adds[1], "Name"), "ChildFolder");
        let item_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDITEM"))
            .collect();
        assert_eq!(
            item_adds.len(),
            2,
            "the named top item and the child's item, and not the top's unnamed one"
        );
        let folders: Vec<Uuid> = item_adds
            .iter()
            .map(|body| form_uuid(body, "Folder"))
            .collect();
        assert!(
            folders.contains(&top_copy),
            "the named item's copy lands in the top copy: {folders:?}"
        );
        assert!(
            folders.contains(&child_copy),
            "the child's item lands in the child copy: {folders:?}"
        );
        assert!(
            !recorded.iter().any(|body| {
                body.contains("METHOD=GETITEM") && body.contains(&format!("ID={ITEM_X}"))
            }),
            "the item the bucket did not name is never read"
        );
    }

    /// A folder the service does not have is the connector's null (630-650):
    /// the module's alert (204), and no further call — the root is never read
    /// for it.
    #[tokio::test]
    async fn a_missing_folder_is_the_refusal() {
        let give = MockGive::new();
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(give.methods(), ["METHOD=GETFOLDER"]);
        let FolderResult::Refused(text) = outcome else {
            panic!("the refusal: {outcome:?}");
        };
        assert_eq!(text, REFUSE_NO_FOLDER_GIVE);
    }

    /// The deny set (1539) is checked before the root read (1545): a denied top
    /// folder is the alert and reaches no further service. Swapping the two
    /// would make this test see a `GETROOTFOLDER` the pin never makes.
    #[tokio::test]
    async fn a_denied_top_folder_is_refused_before_the_root_read() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 14, 1, "Trash", SENDER),
        );
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            ["METHOD=GETFOLDER"],
            "the pin denies at 1539, ahead of the root read at 1545"
        );
        let FolderResult::Refused(text) = outcome else {
            panic!("the refusal: {outcome:?}");
        };
        assert_eq!(text, REFUSE_NO_FOLDER_GIVE);
    }

    /// A denied child is the recursion's logged null return (1481-1485): the
    /// skip takes its copy and its content read with it, and the sibling goes
    /// on — its own item given, the recursion's filter-free give and all.
    #[tokio::test]
    async fn a_denied_child_is_skipped_and_its_sibling_goes_on() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.folders).insert(
            CHILD_FOLDER,
            getfolder_reply(CHILD_FOLDER, GIVEN_FOLDER, 16, 1, "LostAndFound", SENDER),
        );
        lock(&give.folders).insert(
            SIBLING_FOLDER,
            getfolder_reply(SIBLING_FOLDER, GIVEN_FOLDER, 6, 1, "SiblingFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[
                    folder_row(CHILD_FOLDER, GIVEN_FOLDER, 16, 1, "LostAndFound", SENDER),
                    folder_row(SIBLING_FOLDER, GIVEN_FOLDER, 6, 1, "SiblingFolder", SENDER),
                ],
                &[],
            ),
        );
        lock(&give.contents).insert(
            SIBLING_FOLDER,
            content_reply(&[], &[item_row(ITEM_C, "ItemC", FULL)]),
        );
        lock(&give.items).insert(ITEM_C, item_reply_for(ITEM_C, "ItemC", FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETFOLDER",
                "METHOD=GETFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=ADDITEM",
            ],
            "the denied child is read and skipped; the sibling is read, stored, and its item given"
        );
        let FolderResult::Given(given) = outcome else {
            panic!("the sibling's branch is given: {outcome:?}");
        };
        assert!(given.alerts.is_empty());
        let recorded = lock(&give.recorded).clone();
        assert!(
            !recorded.iter().any(|body| {
                body.contains("METHOD=GETFOLDERCONTENT")
                    && body.contains(&format!("FOLDER={CHILD_FOLDER}"))
            }),
            "the denied child's content is never read"
        );
        let folder_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDFOLDER"))
            .collect();
        assert_eq!(
            folder_adds.len(),
            2,
            "the top and the sibling, not the denied child"
        );
        assert_eq!(form_field(folder_adds[1], "Name"), "SiblingFolder");
    }

    /// No root for the recipient is the module's null (1550-1555, answered at
    /// 204): the refusal, and the folder copy was never made.
    #[tokio::test]
    async fn a_recipient_without_a_root_is_refused() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        *lock(&give.root) = Some(result_reply(false));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(give.methods(), ["METHOD=GETFOLDER", "METHOD=GETROOTFOLDER"]);
        let FolderResult::Refused(text) = outcome else {
            panic!("the refusal: {outcome:?}");
        };
        assert_eq!(text, REFUSE_NO_FOLDER_GIVE);
    }

    /// A `GetFolderContent` the service refuses answers null (215-216) and the
    /// pin's `foreach` over it throws (1565): the job halts. The folder copy
    /// stored before the stop stays with the recipient — the first `ADDFOLDER`
    /// is on the record.
    #[tokio::test]
    async fn a_refused_content_read_halts_the_give() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.contents).insert(GIVEN_FOLDER, result_reply(false));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT"
            ],
            "the halt is the content read; the copy before it stands"
        );
        assert!(
            matches!(outcome, FolderResult::Halted { .. }),
            "{outcome:?}"
        );
    }

    /// A transport failure on the content read answers the connector's empty
    /// collection (233-238): the folder is copied empty and the give goes on —
    /// no halt, no item, no alert.
    #[tokio::test]
    async fn a_failed_content_read_copies_the_folder_empty() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.content_errors).push(GIVEN_FOLDER);
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT"
            ]
        );
        let FolderResult::Given(given) = outcome else {
            panic!("the empty copy is given: {outcome:?}");
        };
        assert!(given.alerts.is_empty());
        assert_eq!(given.folder.name, "GivenFolder");
    }

    /// An `AddFolder` transport failure is the pin's uncaught throw (344-358,
    /// the connector does not catch there): the job halts. A refused answer
    /// would not — the pin discards the boolean (1560).
    #[tokio::test]
    async fn a_transport_failure_on_the_folder_store_halts() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        *lock(&give.fail_folder_adds) = true;
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER"
            ]
        );
        assert!(
            matches!(outcome, FolderResult::Halted { .. }),
            "{outcome:?}"
        );
    }

    /// The per-item refusal (1578) is an alert and no store — the folder is
    /// still created and returned — and a no-copy source is removed after its
    /// copy, by the sender's own principal, as the item give's own removal is.
    #[tokio::test]
    async fn a_folder_item_refusal_alerts_and_a_no_copy_source_is_removed() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[],
                &[
                    item_row(ITEM_A, "ItemA", FULL & !PERM_TRANSFER),
                    item_row(ITEM_C, "ItemC", NO_COPY),
                ],
            ),
        );
        lock(&give.items).insert(
            ITEM_A,
            item_reply_for(ITEM_A, "ItemA", FULL & !PERM_TRANSFER),
        );
        lock(&give.items).insert(ITEM_C, item_reply_for(ITEM_C, "ItemC", NO_COPY));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER, ITEM_A, ITEM_C]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=GETITEM",
                "METHOD=ADDITEM",
                "METHOD=DELETEITEMS",
            ],
            "the refused item is read and dropped; the no-copy one is stored and then removed"
        );
        let FolderResult::Given(given) = outcome else {
            panic!("the folder is given either way: {outcome:?}");
        };
        assert_eq!(
            given.alerts,
            ["Item doesn't have the Transfer permission."],
            "the per-item refusal is the alert the pin raises at 1578"
        );
        let recorded = lock(&give.recorded).clone();
        let delete = recorded
            .iter()
            .find(|body| body.contains("METHOD=DELETEITEMS"))
            .cloned()
            .expect("the removal");
        assert!(delete.contains(&format!("PRINCIPAL={SENDER}")), "{delete}");
        assert!(delete.contains(&format!("ITEMS[]={ITEM_C}")), "{delete}");
        let item_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDITEM"))
            .collect();
        assert_eq!(item_adds.len(), 1, "the refused item is not stored");
        assert_eq!(
            form_uuid(item_adds[0], "Folder"),
            given.folder.id,
            "the stored copy lands in the new folder"
        );
    }

    /// The walk's gate is the pin's single presence read (167): a recipient the
    /// frame can see gets the folder copy's walk — one transaction the walk
    /// drew (2696), the copies' blocks and items in the walk's order, and the
    /// served item's every mapped field, its masks apart and its flags through
    /// the pin's wire mask. The served tree also carries the cycle
    /// the pin's recursion stack-overflows: the child names itself, the fetch's
    /// visited guard closes the second visit, and the walk's read-once provider
    /// answers the repeat visit empty, leaving the flush its block makes.
    #[tokio::test]
    async fn the_walk_runs_for_a_recipient_the_frame_can_see() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        // The child below the copy, serving an item and naming itself.
        lock(&give.contents).insert(
            NESTED_FOLDER,
            content_reply(
                &[folder_row(
                    NESTED_FOLDER,
                    NESTED_FOLDER,
                    6,
                    1,
                    "Nested",
                    SENDER,
                )],
                &[item_row(ITEM_D, "ItemD", FULL)],
            ),
        );
        let (_base, client) = mock_service(give.clone()).await;
        let frame = seated_frame(RECIPIENT).await;
        // The copy's own collection: the walk reads it back over the id the
        // store drew, which the test cannot know beforehand, so the mock
        // registers this reply for every folder an `ADDFOLDER` carries in. The
        // item is the rich row, so each mapped field's value reads back where
        // no other field's could.
        *lock(&give.adds_serve) = Some(content_reply(
            &[folder_row(
                NESTED_FOLDER,
                GIVEN_FOLDER,
                6,
                1,
                "Nested",
                SENDER,
            )],
            &[item_row_rich(ITEM_C)],
        ));
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        let FolderResult::Given(given) = outcome else {
            panic!("the visible recipient is given: {outcome:?}");
        };
        assert_eq!(
            given.packets.len(),
            3,
            "the top's packet, the child's, and the flush the cycle's repeat visit leaves"
        );
        let (first, child, flush) = (&given.packets[0], &given.packets[1], &given.packets[2]);
        assert_eq!(first.agent_data.agent_id, RECIPIENT);
        assert_ne!(
            first.agent_data.transaction_id,
            Uuid::nil(),
            "the walk drew its own transaction (2696)"
        );
        assert_eq!(
            child.agent_data.transaction_id, first.agent_data.transaction_id,
            "one transaction for the whole walk"
        );
        assert_eq!(
            flush.agent_data.transaction_id,
            first.agent_data.transaction_id
        );
        assert_eq!(first.folder_data.len(), 1, "the top copy's block");
        assert_eq!(
            first.folder_data[0].folder_id, given.folder.id,
            "the block names the copy, whose id the store drew"
        );
        assert_eq!(first.folder_data[0].parent_id, given.folder.parent);
        assert_eq!(first.item_data.len(), 1, "the copy's collection, as served");
        let rich = &first.item_data[0];
        assert_eq!(rich.item_id, ITEM_C);
        assert_eq!(rich.asset_id, RICH_ASSET, "the asset id");
        assert_eq!(rich.folder_id, RICH_FOLDER, "the folder the row names");
        assert_eq!(
            rich.creator_id, RICH_CREATOR,
            "the creator text through the pin's own parse"
        );
        assert_eq!(rich.owner_id, RECIPIENT, "the row's owner");
        assert_eq!(rich.group_id, RICH_GROUP, "the group id");
        assert!(rich.group_owned, "the row's GroupOwned");
        assert_eq!(
            rich.base_mask, RICH_BASE,
            "the base mask, and not another field's"
        );
        assert_eq!(rich.owner_mask, FULL, "the current permissions");
        assert_eq!(rich.group_mask, RICH_GROUP_MASK, "the group mask");
        assert_eq!(rich.everyone_mask, RICH_EVERYONE, "the everyone mask");
        assert_eq!(
            rich.next_owner_mask, RICH_NEXT,
            "the next-owner mask, and not the current one"
        );
        assert_eq!(rich.type_, 6, "the asset type, and not the inventory type");
        assert_eq!(
            rich.inv_type, 8,
            "the inventory type, and not the asset type"
        );
        assert_eq!(
            rich.flags, 0x0020_00ff,
            "the pin's 0x2000ff wire mask (2821) over the row's 0x0021_00ff"
        );
        assert_eq!(rich.sale_type, 2, "the sale type");
        assert_eq!(rich.sale_price, 137, "the sale price");
        assert_eq!(
            rich.name,
            "RichItem\0".as_bytes(),
            "StringToBytes256's terminator (Util.cs 2880-2883)"
        );
        assert_eq!(
            rich.description,
            "a rich description\0".as_bytes(),
            "and the description's"
        );
        assert_eq!(rich.creation_date, 1600000000, "the creation date");
        assert_eq!(
            child.folder_data[0].folder_id, NESTED_FOLDER,
            "the child's block, in the walk's order"
        );
        assert_eq!(child.item_data.len(), 1);
        assert_eq!(
            child.item_data[0].item_id, ITEM_D,
            "the child's item, given unfiltered as the recursion gives it"
        );
        assert_eq!(flush.folder_data.len(), 1);
        assert_eq!(
            flush.folder_data[0].folder_id, NESTED_FOLDER,
            "the repeat visit's block, flushed empty"
        );
        assert!(flush.item_data.is_empty());
    }

    /// The walk's two ceilings and its pending bound, injected:
    /// [`walk_copies`] takes the ceilings as parameters, as the IAR drive's
    /// tree fetch does, so a test drives the refusals without serving
    /// sixty-five thousand rows. Each ceiling stops the walk with its own
    /// readout reported once, a queue past the folder ceiling refuses before
    /// its third push, and under the ceilings the same tree walks into its
    /// packets — the root's with its two items taken from the end of the list,
    /// as the pin does, then the child's with its one.
    #[tokio::test]
    async fn the_walk_ceiling_stops_the_walk_and_reports_the_bound() {
        let _guard = WALK_METRICS.lock().await;
        let give = MockGive::new();
        lock(&give.contents).insert(
            ROOT_COPY,
            content_reply(
                &[folder_row(
                    NESTED_FOLDER,
                    ROOT_COPY,
                    6,
                    1,
                    "Nested",
                    RECIPIENT,
                )],
                &[
                    item_row(ITEM_C, "ItemC", FULL),
                    item_row(ITEM_D, "ItemD", FULL),
                ],
            ),
        );
        lock(&give.contents).insert(
            NESTED_FOLDER,
            content_reply(&[], &[item_row(ITEM_E, "ItemE", FULL)]),
        );
        let (_base, client) = mock_service(give.clone()).await;
        let root = FolderCopy {
            id: ROOT_COPY,
            parent: ROOT_FOLDER,
            type_: 6,
            name: "RootCopy".into(),
            version: 1,
        };

        let packets = walk_copies(RECIPIENT, &root, &client, 10, 10)
            .await
            .expect("under both ceilings the tree walks");
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].folder_data[0].folder_id, ROOT_COPY);
        assert_eq!(packets[0].item_data.len(), 2);
        assert_eq!(
            packets[0].item_data[0].item_id, ITEM_D,
            "the pin takes the items from the end of the list"
        );
        assert_eq!(packets[0].item_data[1].item_id, ITEM_C);
        assert_eq!(packets[1].folder_data[0].folder_id, NESTED_FOLDER);
        assert_eq!(packets[1].item_data.len(), 1);
        assert_eq!(packets[1].item_data[0].item_id, ITEM_E);

        // The item ceiling: the root's two items are past one.
        let items_before = refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_ITEMS);
        let tree = walk_copies(RECIPIENT, &root, &client, 10, 1).await;
        assert!(
            matches!(tree, Err(())),
            "a walk past the item ceiling fails instead of collecting it whole: {tree:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_ITEMS),
            items_before + 1,
            "the refusal reports `region.give-walk-items` once"
        );

        // The folder ceiling: the root plus the child are past one folder.
        let folders_before = refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_FOLDERS);
        let tree = walk_copies(RECIPIENT, &root, &client, 1, 10).await;
        assert!(
            matches!(tree, Err(())),
            "a walk past the folder ceiling fails instead of collecting it whole: {tree:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_FOLDERS),
            folders_before + 1,
            "the refusal reports `region.give-walk-folders` once"
        );

        // The pending bound: the wide root names three children, so a
        // two-folder ceiling is past before any child is visited — the queue
        // itself is charged, not only the folders walked.
        lock(&give.contents).insert(
            WIDE_COPY,
            content_reply(
                &[
                    folder_row(WIDE_CHILD_1, WIDE_COPY, 6, 1, "WideOne", RECIPIENT),
                    folder_row(WIDE_CHILD_2, WIDE_COPY, 6, 1, "WideTwo", RECIPIENT),
                    folder_row(NESTED_FOLDER, WIDE_COPY, 6, 1, "Nested", RECIPIENT),
                ],
                &[],
            ),
        );
        let wide = FolderCopy {
            id: WIDE_COPY,
            parent: ROOT_FOLDER,
            type_: 6,
            name: "WideCopy".into(),
            version: 1,
        };
        let pending_before = refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_FOLDERS);
        let reads = || {
            lock(&give.recorded)
                .iter()
                .filter(|body| body.contains("METHOD=GETFOLDERCONTENT"))
                .count()
        };
        let reads_before = reads();
        let tree = walk_copies(RECIPIENT, &wide, &client, 2, 10).await;
        assert!(
            matches!(tree, Err(())),
            "a pending queue past the ceiling fails the walk: {tree:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_FOLDERS),
            pending_before + 1,
            "the pending bound reports `region.give-walk-folders` too"
        );
        assert_eq!(
            reads(),
            reads_before + 1,
            "the queue bound stops the walk before it reads any queued child's collection"
        );
    }

    /// The production item ceiling on the real path: the walk's own call passes
    /// [`MAX_WALK_FOLDERS`] and [`MAX_WALK_ITEMS`], and a copy tree whose seven
    /// children hold 9,999 items each — 69,993, past the production 65,536 and
    /// under every per-reply bound — halts the give the way the injected test
    /// shows the walk failing: no packets, the refusal reported once under
    /// `region.give-walk-items`, and the folder copy stored before the stop
    /// staying with the recipient.
    #[tokio::test]
    async fn a_walk_past_the_production_item_ceiling_halts_the_give() {
        let _guard = WALK_METRICS.lock().await;
        let count = || refuse_count(&ferroan_diag::metrics(), REGION_GIVE_WALK_ITEMS);
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        // The top copy names seven children, each holding 9,999 minimal rows —
        // under `inventory.content-rows`'s 10,000 and the reply's 8 MiB, so the
        // per-reply bounds do not stop the walk before the total does.
        let children: Vec<String> = (0..7u128)
            .map(|step| {
                folder_row(
                    Uuid::from_u128(0x626_0090 + step),
                    Uuid::nil(),
                    6,
                    1,
                    "Fat",
                    SENDER,
                )
            })
            .collect();
        *lock(&give.adds_serve) = Some(content_reply(&children, &[]));
        for step in 0..7u128 {
            let rows: Vec<String> = (0..9_999u128)
                .map(|row| {
                    format!(
                        "<ID>{}</ID>",
                        Uuid::from_u128(0x626_1000 + step * 10_000 + row)
                    )
                })
                .collect();
            lock(&give.contents).insert(
                Uuid::from_u128(0x626_0090 + step),
                content_reply(&[], &rows),
            );
        }
        let (_base, client) = mock_service(give.clone()).await;
        let frame = seated_frame(RECIPIENT).await;
        let before = count();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert!(
            matches!(outcome, FolderResult::Halted { .. }),
            "{outcome:?}"
        );
        assert_eq!(
            count(),
            before + 1,
            "the refusal reports `region.give-walk-items` once"
        );
        let recorded = lock(&give.recorded).clone();
        assert!(
            recorded
                .iter()
                .any(|body| body.contains("METHOD=ADDFOLDER")),
            "the folder copy stored before the walk stands"
        );
    }

    /// The give job's two ceilings and the queue bound, injected the way
    /// [`walk_copies`] takes them: [`give_folder_service`] receives both
    /// ceilings as parameters, so each refusal is driven through the real job
    /// — a chain past a two-folder ceiling halts at the third copy, a wide top
    /// folder past the same ceiling halts before its third child is queued, a
    /// named item past a one-item ceiling halts at the second — with the
    /// copies and the item stored before the stop standing, and each readout
    /// reported once under its own id.
    #[tokio::test]
    async fn the_give_ceilings_stop_the_give_and_report_the_bound() {
        // The folder ceiling: GIVEN -> CHAIN_1 -> CHAIN_2 is a chain of three
        // copies, and a two-folder ceiling stops the job at the third, which
        // is read first, as the pin orders it.
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.folders).insert(
            CHAIN_1,
            getfolder_reply(CHAIN_1, GIVEN_FOLDER, 6, 1, "Chain1", SENDER),
        );
        lock(&give.folders).insert(
            CHAIN_2,
            getfolder_reply(CHAIN_2, CHAIN_1, 6, 1, "Chain2", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[folder_row(CHAIN_1, GIVEN_FOLDER, 6, 1, "Chain1", SENDER)],
                &[],
            ),
        );
        lock(&give.contents).insert(
            CHAIN_1,
            content_reply(&[folder_row(CHAIN_2, CHAIN_1, 6, 1, "Chain2", SENDER)], &[]),
        );
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let folders_before = refuse_count(&ferroan_diag::metrics(), REGION_GIVE_FOLDERS);
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            2,
            10,
        )
        .await;
        assert!(
            matches!(outcome, FolderResult::Halted { .. }),
            "{outcome:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_GIVE_FOLDERS),
            folders_before + 1,
            "the refusal reports `region.give-folders` once"
        );
        let recorded = lock(&give.recorded).clone();
        let folder_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDFOLDER"))
            .collect();
        assert_eq!(
            folder_adds.len(),
            2,
            "the two copies stored before the stop stand"
        );
        assert_eq!(form_uuid(folder_adds[0], "ParentID"), ROOT_FOLDER);
        assert_eq!(
            form_uuid(folder_adds[1], "ParentID"),
            form_uuid(folder_adds[0], "ID"),
            "the chain hangs the second copy off the first"
        );

        // The queue bound: the same two-folder ceiling, but the top names
        // three children — the job halts when the third push would take the
        // pending queue past the ceiling, before any child is copied, so only
        // the top's copy stands.
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        for (id, name) in [
            (CHAIN_1, "Chain1"),
            (CHAIN_2, "Chain2"),
            (CHAIN_3, "Chain3"),
        ] {
            lock(&give.folders).insert(id, getfolder_reply(id, GIVEN_FOLDER, 6, 1, name, SENDER));
            lock(&give.contents).insert(id, empty_content());
        }
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[
                    folder_row(CHAIN_1, GIVEN_FOLDER, 6, 1, "Chain1", SENDER),
                    folder_row(CHAIN_2, GIVEN_FOLDER, 6, 1, "Chain2", SENDER),
                    folder_row(CHAIN_3, GIVEN_FOLDER, 6, 1, "Chain3", SENDER),
                ],
                &[],
            ),
        );
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let queued_before = refuse_count(&ferroan_diag::metrics(), REGION_GIVE_FOLDERS);
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            2,
            10,
        )
        .await;
        assert!(
            matches!(outcome, FolderResult::Halted { .. }),
            "{outcome:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_GIVE_FOLDERS),
            queued_before + 1,
            "the queue bound reports `region.give-folders` once"
        );
        let recorded = lock(&give.recorded).clone();
        let folder_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDFOLDER"))
            .collect();
        assert_eq!(
            folder_adds.len(),
            1,
            "the job halts at the third push, before any child is copied"
        );

        // The item ceiling: the top's two named items under a one-item
        // ceiling, the first item stored before the second's refusal.
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[],
                &[
                    item_row(ITEM_A, "ItemA", FULL),
                    item_row(ITEM_C, "ItemC", FULL),
                ],
            ),
        );
        lock(&give.items).insert(ITEM_A, item_reply_for(ITEM_A, "ItemA", FULL));
        lock(&give.items).insert(ITEM_C, item_reply_for(ITEM_C, "ItemC", FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let items_before = refuse_count(&ferroan_diag::metrics(), REGION_GIVE_ITEMS);
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER, ITEM_A, ITEM_C]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            100,
            1,
        )
        .await;
        assert!(
            matches!(outcome, FolderResult::Halted { .. }),
            "{outcome:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_GIVE_ITEMS),
            items_before + 1,
            "the refusal reports `region.give-items` once"
        );
        let recorded = lock(&give.recorded).clone();
        assert_eq!(
            recorded
                .iter()
                .filter(|body| body.contains("METHOD=ADDITEM"))
                .count(),
            1,
            "the first item went through before the ceiling stopped the second"
        );
    }

    /// A cyclic sender subtree: the child's served collection names the top
    /// folder again. The pin's native recursion recurses until its stack
    /// overflows; the job's visited set closes the repeat visit, so the give
    /// completes with exactly the two copies and no third.
    #[tokio::test]
    async fn a_cyclic_sender_tree_closes_where_the_pins_recursion_would_overflow() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.folders).insert(
            CHILD_FOLDER,
            getfolder_reply(CHILD_FOLDER, GIVEN_FOLDER, 6, 3, "ChildFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[folder_row(
                    CHILD_FOLDER,
                    GIVEN_FOLDER,
                    6,
                    3,
                    "ChildFolder",
                    SENDER,
                )],
                &[],
            ),
        );
        lock(&give.contents).insert(
            CHILD_FOLDER,
            content_reply(
                &[folder_row(
                    GIVEN_FOLDER,
                    CHILD_FOLDER,
                    6,
                    1,
                    "GivenFolder",
                    SENDER,
                )],
                &[],
            ),
        );
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        let FolderResult::Given(given) = outcome else {
            panic!("the cycle closes and the give completes: {outcome:?}");
        };
        assert!(given.alerts.is_empty());
        assert!(
            given.packets.is_empty(),
            "no recipient in the region, no walk"
        );
        let recorded = lock(&give.recorded).clone();
        let folder_adds: Vec<&String> = recorded
            .iter()
            .filter(|body| body.contains("METHOD=ADDFOLDER"))
            .collect();
        assert_eq!(
            folder_adds.len(),
            2,
            "the repeat visit of the top folder adds no third copy"
        );
        assert_eq!(
            form_uuid(folder_adds[1], "ParentID"),
            form_uuid(folder_adds[0], "ID"),
            "the child copy hangs off the top copy"
        );
    }

    /// The pin raises each item refusal alert inside the walk (1512, 1578), so
    /// an alert already sent stays sent when a later folder's read throws: a
    /// refused item followed by a refused content read halts the give carrying
    /// the refusal alert, which the frame then delivers to the sender.
    #[tokio::test]
    async fn a_halted_give_carries_the_item_alerts_it_already_raised() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.folders).insert(
            CHILD_FOLDER,
            getfolder_reply(CHILD_FOLDER, GIVEN_FOLDER, 6, 3, "ChildFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[folder_row(
                    CHILD_FOLDER,
                    GIVEN_FOLDER,
                    6,
                    3,
                    "ChildFolder",
                    SENDER,
                )],
                &[item_row(ITEM_A, "ItemA", FULL & !PERM_TRANSFER)],
            ),
        );
        lock(&give.items).insert(
            ITEM_A,
            item_reply_for(ITEM_A, "ItemA", FULL & !PERM_TRANSFER),
        );
        // 215-216: the service refuses the child's collection; the 200 with a
        // false RESULT is the null the pin's `foreach` throws over.
        lock(&give.contents).insert(CHILD_FOLDER, result_reply(false));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER, ITEM_A]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        let FolderResult::Halted { alerts } = outcome else {
            panic!("the child's refused content read halts the give: {outcome:?}");
        };
        assert_eq!(
            alerts,
            ["Item doesn't have the Transfer permission."],
            "the alert the pin raised at 1578 before the throw travels out with the halt"
        );
    }

    /// Q771's review round: the folder branch's **item give threw**. 1577's
    /// `GiveInventoryItem` carries no `try`, and neither does the 6 argument
    /// `GiveInventoryFolder` whose call the module makes at
    /// `InventoryTransferModule.cs` 200, so the throw escapes 200 and the
    /// module never reaches the bulk update at 213 or the offer message at
    /// 257: the folder copy the give already stored stays with the recipient
    /// and nobody is told about it. A bucket of two items therefore stops at
    /// the first — the second is never read and never copied, and the answer
    /// is the halt and not [`FolderResult::Given`].
    ///
    /// What the drive did before this round is the other half of the claim:
    /// the item loop read only [`GiveOutcome::Refused`], so a throw fell
    /// through, the walk went on to the next item and the partial folder was
    /// announced as given. The frame's own side of it — the halted job
    /// delivers the alerts it raised and sends the recipient no packet and no
    /// message — is `deliver_give`'s `FolderHalted` arm, which the scene's
    /// two-alert halt test reads off both feeds.
    #[tokio::test]
    async fn a_folder_item_whose_store_threw_halts_the_walk_before_the_next_item() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[],
                &[
                    item_row(ITEM_A, "ItemA", FULL),
                    item_row(ITEM_C, "ItemC", FULL),
                ],
            ),
        );
        lock(&give.items).insert(ITEM_A, item_reply_for(ITEM_A, "ItemA", FULL));
        lock(&give.items).insert(ITEM_C, item_reply_for(ITEM_C, "ItemC", FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        // 616's add answers the transport failure the connector does not catch
        // (344-358, 847), which neither 616's call nor 1431's carries a `try`
        // around. The ordinal counts `ADDITEM` posts, so 0 is the first item's.
        *lock(&give.fail_adds) = vec![0];
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER, ITEM_A, ITEM_C]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=ADDITEM"
            ],
            "the walk stops at the item whose store threw, so ITEM_C's `GETITEM` and `ADDITEM` pair never reaches the service"
        );
        let FolderResult::Halted { alerts } = outcome else {
            panic!("1577's throw leaves the folder give: {outcome:?}");
        };
        assert!(
            alerts.is_empty(),
            "neither item was refused before the store threw, so no alert was raised: {alerts:?}"
        );
    }

    /// The same throw one level down, out of the 5 argument recursion's 1510
    /// call: the exception escapes the recursive `GiveInventoryFolder` at 1519
    /// and with it the parent's own loop at 1584-1587, so a child's failed
    /// store stops the whole folder give and not only that child's branch. The
    /// alert the top raised at 1578 before it travels out with the halt, the
    /// way `a_halted_give_carries_the_item_alerts_it_already_raised` carries
    /// one out of a refused content read.
    #[tokio::test]
    async fn a_folder_item_throwing_inside_a_subfolder_halts_the_whole_walk() {
        let give = MockGive::new();
        lock(&give.folders).insert(
            GIVEN_FOLDER,
            getfolder_reply(GIVEN_FOLDER, OBJECT_FOLDER, 6, 1, "GivenFolder", SENDER),
        );
        lock(&give.folders).insert(
            CHILD_FOLDER,
            getfolder_reply(CHILD_FOLDER, GIVEN_FOLDER, 6, 3, "ChildFolder", SENDER),
        );
        lock(&give.contents).insert(
            GIVEN_FOLDER,
            content_reply(
                &[folder_row(
                    CHILD_FOLDER,
                    GIVEN_FOLDER,
                    6,
                    3,
                    "ChildFolder",
                    SENDER,
                )],
                &[item_row(ITEM_A, "ItemA", FULL & !PERM_TRANSFER)],
            ),
        );
        lock(&give.contents).insert(
            CHILD_FOLDER,
            content_reply(&[], &[item_row(ITEM_D, "ItemD", FULL)]),
        );
        lock(&give.items).insert(
            ITEM_A,
            item_reply_for(ITEM_A, "ItemA", FULL & !PERM_TRANSFER),
        );
        lock(&give.items).insert(ITEM_D, item_reply_for(ITEM_D, "ItemD", FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        // The child's item is the only `ADDITEM` the give makes, so ordinal 0
        // is the throw.
        *lock(&give.fail_adds) = vec![0];
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(GIVEN_FOLDER, &[GIVEN_FOLDER, ITEM_A]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert_eq!(
            give.methods(),
            [
                "METHOD=GETFOLDER",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER",
                "METHOD=ADDFOLDER",
                "METHOD=GETFOLDERCONTENT",
                "METHOD=GETITEM",
                "METHOD=ADDITEM"
            ],
            "the top's refused item costs one read, the child is copied and its item read, and the walk stops at the child's store that threw"
        );
        let FolderResult::Halted { alerts } = outcome else {
            panic!("1510's throw escapes the recursion and the whole give: {outcome:?}");
        };
        assert_eq!(
            alerts,
            ["Item doesn't have the Transfer permission."],
            "the top's refusal alert was raised at 1578 before the child threw, and travels out with the halt"
        );
    }

    /// The recording's own call order for the plain tree: the rig's case names
    /// the folder and both of its top items, and the drive's sequence over the
    /// same tree — the fixture's own ids, the same two levels, the same three
    /// items — equals the recording's `calls` narrowed to the service methods.
    /// The order the tests above hand-write is thereby tied to the pin's
    /// recording rather than to a transcription of it.
    #[tokio::test]
    async fn the_plain_folder_give_makes_the_calls_the_recording_carries() {
        let case = recorded_case("folder-plain");
        assert_eq!(
            case["input"]["singleIdBucket"],
            serde_json::Value::Bool(false),
            "the case the tree below reproduces"
        );
        let given = recorded_id(&case["expected"]["folders"][0]["id"]);
        let child = recorded_id(&case["expected"]["folders"][1]["id"]);
        let item_a = recorded_id(&case["expected"]["folderItems"][0]["item_id"]);
        let item_b = recorded_id(&case["expected"]["folderItems"][1]["item_id"]);
        let item_c = recorded_id(&case["expected"]["folderItems"][2]["item_id"]);

        let give = MockGive::new();
        lock(&give.folders).insert(
            given,
            getfolder_reply(given, OBJECT_FOLDER, 6, 1, "Given Folder", SENDER),
        );
        lock(&give.folders).insert(
            child,
            getfolder_reply(child, given, 6, 1, "Child Folder", SENDER),
        );
        lock(&give.contents).insert(
            given,
            content_reply(
                &[folder_row(child, given, 6, 1, "Child Folder", SENDER)],
                &[
                    item_row(item_a, "Given Folder Item A", FULL),
                    item_row(item_b, "Given Folder Item B", FULL),
                ],
            ),
        );
        lock(&give.contents).insert(
            child,
            content_reply(&[], &[item_row(item_c, "Given Folder Item C", FULL)]),
        );
        for item in [item_a, item_b, item_c] {
            lock(&give.items).insert(item, item_reply_for(item, "Item", FULL));
        }
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(given, &[given, item_a, item_b]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert!(
            matches!(outcome, FolderResult::Given(_)),
            "the rig's tree is given whole: {outcome:?}"
        );
        assert_eq!(
            give.methods(),
            recorded_service_calls(&case),
            "the drive's service sequence is the recording's own calls"
        );
    }

    /// The recording's single-id bucket: the bucket names the folder alone, so
    /// the top's two items are skipped (1567's `ids.Remove` filter reads them
    /// and gives nothing) and the child's item still goes whole (1508-1514) —
    /// the drive's sequence equals the recording's narrowed `calls`, which
    /// carries no top `getItem` and no top `addItem`.
    #[tokio::test]
    async fn the_single_id_bucket_gives_only_what_the_recording_gives() {
        let case = recorded_case("folder-single-id");
        assert_eq!(
            case["input"]["singleIdBucket"],
            serde_json::Value::Bool(true),
            "the case the tree below reproduces"
        );
        let given = recorded_id(&case["expected"]["folders"][0]["id"]);
        let child = recorded_id(&case["expected"]["folders"][1]["id"]);
        let item_a = Uuid::from_u128(0x626_00a4);
        let item_b = Uuid::from_u128(0x626_00a5);
        let item_c = recorded_id(&case["expected"]["folderItems"][0]["item_id"]);

        let give = MockGive::new();
        lock(&give.folders).insert(
            given,
            getfolder_reply(given, OBJECT_FOLDER, 6, 1, "Given Folder", SENDER),
        );
        lock(&give.folders).insert(
            child,
            getfolder_reply(child, given, 6, 1, "Child Folder", SENDER),
        );
        lock(&give.contents).insert(
            given,
            content_reply(
                &[folder_row(child, given, 6, 1, "Child Folder", SENDER)],
                &[
                    item_row(item_a, "Given Folder Item A", FULL),
                    item_row(item_b, "Given Folder Item B", FULL),
                ],
            ),
        );
        lock(&give.contents).insert(
            child,
            content_reply(&[], &[item_row(item_c, "Given Folder Item C", FULL)]),
        );
        lock(&give.items).insert(item_c, item_reply_for(item_c, "Item C", FULL));
        *lock(&give.root) = Some(folder_reply(ROOT_FOLDER));
        let (_base, client) = mock_service(give.clone()).await;
        let frame = bare_frame();
        let outcome = give_folder_service(
            &frame,
            &folder_target(given, &[given]),
            SENDER,
            RECIPIENT,
            &client,
            true,
            false,
            MAX_GIVE_FOLDERS,
            MAX_GIVE_ITEMS,
        )
        .await;
        assert!(
            matches!(outcome, FolderResult::Given(_)),
            "the child's branch is given: {outcome:?}"
        );
        assert_eq!(
            give.methods(),
            recorded_service_calls(&case),
            "the single-id bucket gives the recording's nine service calls"
        );
    }
}
