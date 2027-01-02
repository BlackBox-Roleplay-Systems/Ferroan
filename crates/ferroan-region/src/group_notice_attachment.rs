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

// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (`OnInstantMessage` 342-355 and its `GroupNoticeInventoryAccepted` arm
//      535-587 and `GroupNoticeInventoryDeclined` arm 589-648,
//      `NoticeAttachmentsFolder` 677 and `HoldNoticeAttachment` 685-719, and the
//      create path's 501 call site of the hold, which
//      `crates/ferroan-region/src/group_notice_send.rs` reaches through)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (`GiveInventoryItem` 1206-1444, which 577-578 calls; ported in full by
//      P5.32 as `crates/ferroan-region/src/give_drive.rs`, and called from here
//      and not re-ported)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandlerImprovedInstantMessage` 9126-9149, `SendInventoryItemCreateUpdate` 2867-2918
//      and `SendAgentAlertMessage` 3232-3244)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: a region with no `[InventoryService] InventoryServerURI` has
//   no service to ask, and 577's give, 624's item read and 628's folder read each
//   answer the pin's null rather than throwing out of the handler — the pin's
//   `scene.InventoryService` is never null on a loaded scene — so the accept
//   alerts 576's default text, the one place that string is reachable, and the
//   decline takes 626's silent return; a connector call that fails on the wire is
//   logged and answered the same null, 560 and 624 having no `try` of their own,
//   and 690's folder read is the null the pin's own connector answers out of its
//   catch at `XInventoryServicesConnector.cs` 642-647, so 691's `AddFolder` runs
//   after it; 639's `MoveItems` answer is discarded by the pin and logged here on a
//   false and the arm goes on to 647, while a throw there is not an answer and ends
//   the decline, 500's propagating through 639 with no `try` to catch it, and 1431's
//   add leaving 577's give with the job spent and no alert and no 586; 641-645's
//   `if (itemCopy == null)` is dead in the pin, the local having been null-checked
//   at 625 and reassigned nowhere, and is not ported; 552's `new
//   UUID(im.binaryBucket, 0)` is read as the sixteen bytes in the order the fixture
//   records `ToBytes` writing at 1193, which is the order `Uuid::from_bytes` reads;
//   the two arms take a place from Q942's `region.group-notice-posts` budget and not
//   one of their own, the pin running all three dialogs inside the one handler's job
//   queue; and 586's and 647's create-update is posted through the frame's
//   named-recipient door, addressed to the client the pin's `remoteClient` is and
//   not to an owner resolved off the row, the row itself keeping the `OwnerID` the
//   service holds. The pin sends to `remoteClient` either way.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q771 (row P5.29): the region's answer to a notice's attachment being taken or
//! refused — the two arms after [`super::group_notice_send`]'s, and the group's own
//! copy of the attachment that the create path stores.
//!
//! Three pieces of `GroupsModule.cs`, and the reason they are one file is that the
//! pin has them in one file and two of the three are called by the other:
//!
//! * [`hold_notice_attachment`], 677's `NoticeAttachmentsFolder` and 685-719's
//!   `HoldNoticeAttachment`. The create path calls it at 501 — `item == null ? null
//!   : HoldNoticeAttachment(scene, GroupID, item) ?? item` — and 499-500's comment
//!   says why: "the group keeps its own copy of the attachment, as SL's notices do,
//!   so a member who opens the notice later still gets it when the sender has since
//!   deleted or changed theirs." Without it the notice carries the sender's item,
//!   which is the pin's own `?? item` fallback and what
//!   [`super::group_notice_send`] recorded before this row landed.
//! * The accept arm, 535-587. 537's gate, 540's notice id and 546's zero test, then
//!   548-558's folder, 560-567's notice read, 570-572's giver, and 577-578's give
//!   with 580-584's refusal alert and 586's create-update.
//! * The decline arm, 589-648. The same gate and the same two tests, then
//!   613-617's three-way refusal, 624-626's item read, 628-633's trash folder,
//!   632 and 636's two silent returns, 638-639's move and 647's create-update.
//!
//! The packet is the create path's packet. A notice is sent as an instant message,
//! so it is answered as one: the viewer that was sent a notice answers with an
//! `ImprovedInstantMessage` whose `MessageBlock.Dialog` is
//! `InstantMessageDialog.GroupNoticeInventoryAccepted`, 33, or
//! `GroupNoticeInventoryDeclined`, 34, and `HandlerImprovedInstantMessage`
//! (`LLClientView.cs` 9126-9149) builds a `GridInstantMessage` from it and raises
//! `OnInstantMessage` as it does for dialog 32. The two values are measured on the
//! pin's own OpenMetaverse assembly and recorded twice in
//! [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt):
//! `env dialog_group_notice_inventory_accepted=33` and
//! `env dialog_group_notice_inventory_declined=34`. The circuit's dialog switch is
//! `crates/ferroan-client/src/circuit.rs` and the post's decoded shape
//! `crates/ferroan-client/src/group_notice_attachment.rs`; the region's half is
//! here.
//!
//! The two arms read the notice the viewer was *sent*, and not one the viewer
//! names: 540 and 594 both take `im.imSessionID`, which `CreateGroupNoticeIM`
//! stamps with the notice's own id at 1160 and the viewer answers with. That is
//! the difference from the create path, whose 453 mints one, and it is why neither
//! arm tests membership or group powers. 537 and 591 test `m_groupNoticesEnabled`
//! and nothing else, and 560's `GetGroupNotice` carries no permission test at all
//! (`GroupsService.cs` 897-905, which [`GroupsClient::group_notice`] records). What
//! the two arms do test is the item's: 487-489's `Copy` and `Transfer` at send
//! time, 480-483's sender's own item, and 635's own item and already-trashed
//! item at decline.
//!
//! [`GroupsClient::group_notice`]: ferroan_region::groups::GroupsClient::group_notice
//!
//! # The give
//!
//! 577-578's `scene.GiveInventoryItem(remoteClient.AgentId, giver,
//! AttachmentItemID, folderID, out message)` is P5.32's, ported in full as
//! [`ferroan_region::give_drive`]'s `give_service` and called from here and not
//! re-ported: the row names it, and a second copy of 1206-1444 would be a second
//! thing to keep in step with the pin. Its four arguments are the arm's own — the
//! recipient is 354's `remoteClient.AgentId`, the sender is 572's `giver`, the item
//! is the notice's `AttachmentItemID` and the folder is 552's — and its refusal text
//! is what 582 alerts.
//!
//! `giver` is the notice's `AttachmentOwnerID` run through
//! `Util.ParseUniversalUserIdentifier` at 572, which overwrites the `im.toAgentID`
//! 571 put there and so makes that field's value decide nothing. With the hold in
//! place the owner is the **group**, so the give reads the group's own copy and its
//! 1237 owner test compares the group against the group; when the hold answered
//! null the owner is the sender and the give reads the sender's item, which is the
//! pin's fallback and the state the row's "a failed copy leaves the notice pointing
//! at the sender's item" closes on.
//!
//! [`ferroan_region::give_drive`]: ferroan_region::give_drive
//!
//! # What is not here
//!
//! Nothing. The three pieces above are the whole of 535-648, 677 and 685-719, and
//! the one part of the create path they touch is 501's call, which
//! [`super::group_notice_send::GroupNoticeSend::on_instant_message`] makes.
//!
//! The bounds. No new one. The only outside size this file sees is 551-552's
//! `im.binaryBucket`, and the circuit bounds it to the sixteen bytes it can decide
//! from before the post is built, so what arrives here is already fixed-size; the
//! packet's own limit is in front of both. The two arms take a place from Q942's
//! `region.group-notice-posts` budget rather than one of their own, because the pin
//! runs all three dialogs inside the one `OnInstantMessage` handler and on its one
//! job queue (`JobEngine.cs` 66, 5000 jobs), and a second counter would let a flood
//! of 33s and 34s run past the bound the pin's own queue puts on the same handler.
//! `docs/limits/region.group-notice-posts.md` holds the row.
//!
//! [`super::group_notice_send::GroupNoticeSend::on_instant_message`]: super::group_notice_send::GroupNoticeSend::on_instant_message

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_client::{
    DIALOG_GROUP_NOTICE_INVENTORY_ACCEPTED, DIALOG_GROUP_NOTICE_INVENTORY_DECLINED, SceneAnswer,
    SceneReply, SceneResult, WriteHold, WriteHoldRelease,
};
use ferroan_region::buy_drive::create_update_item;
use ferroan_region::give_drive::{give_service, to_inv_item};
use ferroan_region::groups::{GroupsClient, member_agent_id};
use ferroan_region::inventory::{InvFolder, InvItem, InventoryClient};
use ferroan_scene::inventory_transfer::GiveOutcome;
use ferroan_scene::{FOLDER_TYPE_TRASH, TerrainFrame, ViewerAlert};
use ferroan_services::groups::NoticeInfo;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use uuid::Uuid;

/// 677's `public const string NoticeAttachmentsFolder = "Group notice attachments"`,
/// the name of the folder 691 creates under the group's own id. A folder whose id is
/// the group's is one no viewer sees, which 680-684's comment says is the point: the
/// group's copy is not in anybody's inventory tree.
///
/// `pub(crate)` for one reader, `case_15a` in `group_notice_send/tests.rs`, which
/// reads 691's `ADDFOLDER` back by name and holds it against the constant and
/// against the case's own `hold_folder_name` alike. The fixture and the oracle's rig
/// name the string and not this constant — a recording line and a C# literal have no
/// way in — and the region binary's own end-to-end test does not read it either:
/// that one compares 15b's bucket bytes with 15b's `named_folder` id and never
/// inspects the body 691 posted. Nothing outside the binary can reach the module,
/// which `main.rs` declares.
pub(crate) const NOTICE_ATTACHMENTS_FOLDER: &str = "Group notice attachments";

/// `(short)FolderType.None`, the type 691's `InventoryFolderBase` carries.
///
/// `-1`, and not `0`. The first draft of this port typed it as the enum's zero and
/// the fixture now measures the other way: `env folder_type_none=-1`, read from the
/// assembly rather than assumed, with `out hold_folder_type=-1` and
/// `out hold_folder_type_is_none=1` in case 15a as the witness that 691 really did
/// pass it. A folder of type -1 is one no viewer's folder-for-type lookup finds,
/// which is 680-684's "no viewer sees it".
const FOLDER_TYPE_NONE: i32 = -1;

/// The version 691's `InventoryFolderBase` carries, the sixth argument. `1`, and not
/// `0`: [`InventoryClient::add_folder`] sends it as the `Version` field and the
/// service stores what it is given.
const FOLDER_VERSION: i32 = 1;

/// `UUID.ZeroString`, which 616 compares `giver` against. The stored
/// `AttachmentOwnerID` is 508's `attached.Owner.ToString()` — the zero id's text
/// when 507 answered the zero id — so this is the text a notice whose owner is
/// nobody carries, and 616's test is what keeps a decline from moving an item nobody
/// owns.
const UUID_ZERO_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// 576's `string message = "Could not find group notice attached item";`, the text
/// 582 alerts when the give answered null.
///
/// The give overwrites it on every one of its own refusal roads — 1213, 1222, 1228,
/// 1237, 1248 and 1418 each assign `message` before returning null, and 1442 sets it
/// to null on the road that returns the copy — so on the pin this string is reached
/// by nothing. It is reached here by one thing: a region with no
/// `[InventoryService] InventoryServerURI`, whose give never runs and so never
/// assigns it. The pin's `scene.InventoryService` is never null on a loaded scene,
/// which is why the pin has no such road, and the alternative to alerting the string
/// the pin declares would be a silence the pin does not have.
const ALERT_NO_ITEM: &str = "Could not find group notice attached item";

/// `(int)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds`
/// (`InventoryItemBase.cs` 391), the second 710 stamps the held copy with. Its own
/// and not [`ferroan_region::give_drive`]'s, which is private there and which the
/// two other modules that stamp an item at the wall clock
/// (`create_user.rs` 354 and `group_chat.rs` 2461) each carry their own copy of.
fn unix_seconds() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}

/// 685-719: the group's own copy of a notice's attachment.
///
/// 690-692 first, and in the pin's own short-circuit order: `GetFolder(groupID,
/// groupID)` is asked for a folder whose **id is the group's id** and whose
/// principal is the group, and only when that answers null is `AddFolder` called —
/// so a second notice in the same group finds the folder and adds to it, and the
/// folder is made once per group and not once per notice. The `&&` is the pin's and
/// matters: a folder that is already there is not added again, and an `AddFolder`
/// that answers false — 691's `!inventory.AddFolder(...)` — is 690's null.
///
/// The item 694-711 builds is `new InventoryItemBase(UUID.Random(), groupID)`, whose
/// two-argument constructor is `(ID, Owner)` (`InventoryItemBase.cs` 420-424), so
/// the copy is owned by the **group** and not by the sender, and its id is drawn
/// here and not taken from the sender's item. Every field 696-710 names is the
/// sender's item's; the five it does not name — `GroupID`, `GroupOwned`,
/// `SalePrice`, `SaleType` and `ExperienceID` — keep `InventoryItemBase`'s own field
/// initialisers, which are the zero id, false, 0, 0 and the zero id
/// (`InventoryItemBase.cs` 294-405), and `CreationDate` at 710 overwrites the field
/// initialiser's own "now" with `Util.UnixTimeSinceEpoch()`.
///
/// `None` is 692's, 712's false and 717's catch, and 501's `?? item` answers the
/// sender's item for all three: the notice then points at the sender's own, which is
/// the state the row closes on as "a failed copy leaves the notice pointing at the
/// sender's item". The pin's catch at 714-718 logs 716's line and returns null; the
/// three roads that reach it here are logged the same way and not thrown, because a
/// throw would leave the handler and the sender's notice would not be stored at
/// all, where 501's caller stores it either way.
pub async fn hold_notice_attachment(
    inventory: &InventoryClient,
    group: Uuid,
    item: &InvItem,
) -> Option<InvItem> {
    // 690: `inventory.GetFolder(groupID, groupID) == null`. The test is the
    // connector's null and not a throw this function sees: the remote
    // `GetFolder` catches at `XInventoryServicesConnector.cs` 642-647, logs
    // 645's line and returns null at 647, so a transport failure here **is**
    // 690's null and 691's `AddFolder` runs after it. Returning `None` instead
    // would abandon the group's copy on a read failure and leave the notice
    // pointing at the sender's own item through 501's `?? item`, which is 714's
    // state and not this one.
    let found = match inventory.folder(group, group).await {
        Ok(folder) => folder,
        Err(error) => {
            tracing::debug!(
                "ferroan-region: the group notice attachment folder read for {group} failed: {error}; \
                 the connector's own catch at XInventoryServicesConnector.cs 642-647 answers null, so \
                 GroupsModule.cs 690 sees a null and 691's AddFolder runs"
            );
            None
        }
    };
    if found.is_none() {
        // 691: `!inventory.AddFolder(new InventoryFolderBase(groupID,
        // NoticeAttachmentsFolder, groupID, (short)FolderType.None, UUID.Zero, 1))`.
        let folder = InvFolder {
            id: group,
            parent_id: Uuid::nil(),
            name: NOTICE_ATTACHMENTS_FOLDER.to_owned(),
            type_code: FOLDER_TYPE_NONE,
            version: FOLDER_VERSION,
            owner: group,
        };
        match inventory.add_folder(&folder).await {
            Ok(true) => {}
            Ok(false) => return None,
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: the group notice attachment folder for {group} was not added: {error}; \
                     GroupsModule.cs 714-718 logs and keeps no copy"
                );
                return None;
            }
        }
    }
    // 694-711.
    let held = InvItem {
        id: Uuid::new_v4(),
        asset_id: item.asset_id,
        folder: group,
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
        owner: group,
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: 0,
        sale_type: 0,
        creation_date: unix_seconds(),
        experience_id: Uuid::nil(),
    };
    // 712: `return inventory.AddItem(held) ? held : null;`. The pin's connector
    // catches nothing in 413-445 and rethrows at 847, so a transport failure is
    // caught by 714 and this is that one catch.
    match inventory.add_item(&held).await {
        Ok(true) => Some(held),
        Ok(false) => None,
        Err(error) => {
            tracing::debug!(
                "ferroan-region: the group notice attachment copy for {group} was not stored: {error}; \
                 GroupsModule.cs 714-718 logs and keeps no copy"
            );
            None
        }
    }
}

/// What an arm reached, so that a test can say which of the two arms' exits ran and
/// the region can log the ones it does not answer. The pin returns `void` from every
/// one of them; the two that send the viewer something are [`Outcome::Given`] and
/// [`Outcome::Moved`], whose create-update travels the frame's feed and not this
/// call's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 537 or 591, or no connector registered: nothing is read and nothing is sent.
    Off,
    /// 546 or 600: `im.imSessionID` is the zero id, so there is no notice to answer.
    /// Both arms return before 560 or 604 reads one.
    NoNoticeId,
    /// 560-567 or 604-611: no row carries the id the viewer named. Both arms log
    /// under `m_debugEnabled` and return, and neither tells the viewer.
    NoNotice,
    /// Neither arm's test: the circuit's dialog switch admits only 33 and 34, so
    /// this is a region handed a post no arm reads. The pin's `if`/`else if` chain at
    /// 535 and 589 falls past both for any other dialog and does nothing, and running
    /// one arm for an unknown dialog would be a door the pin does not have.
    NotADialog,
    /// 580-584: the give answered null and 582's alert went out with the text it
    /// answered. The text is the give's own and not 576's default on every road but
    /// the one a region with no inventory service takes.
    Refused(String),
    /// 586: the give stored a copy and the viewer was sent its create-update. The two
    /// are the copy's id and the folder it landed in, which is 552's when the block
    /// named one and the give's own resolution when it did not.
    Given { item: Uuid, folder: Uuid },
    /// The give answered neither: `give_folder_service`'s two folder outcomes (1589
    /// and its halt), which belong to the give worker and not to `give_service`.
    /// Unreachable by construction, and logged rather than given an invented refusal
    /// text, because the pin has no third state at 580 and a string the viewer never
    /// reads on the pin would be a string this port made up.
    GiveStopped,
    /// 613-617: the notice carries no attachment — 614's item id is zero, or its
    /// owner is null or the zero id's text. The decline arm's only refusal with no
    /// alert and no log of its own.
    NoAttachment,
    /// 624-626: the decliner holds no item with the attachment's id. Silent, as the
    /// pin's is.
    NoItem,
    /// 628-633: the decliner has no trash folder. 631's debug line and the return.
    NoTrash,
    /// 635's first test: the item is already in the trash. Silent, and the reason a
    /// second decline of the same notice does nothing.
    AlreadyTrashed,
    /// 635's second test: `remoteAgentIDstr == AttachmentOwnerID`, so the decliner is
    /// the attachment's own owner and cannot trash it by declining. Silent, and the
    /// reason a sender who declines their own notice keeps their item.
    OwnAttachment,
    /// 647: the item moved to the trash and the viewer was sent its create-update,
    /// whose folder is the trash 638 put on it. The two are the item's id and the
    /// trash's.
    Moved { item: Uuid, folder: Uuid },
    /// 577's give **threw** rather than answered, so `message` never filled, 580's
    /// null is never answered and neither 582's alert nor 586's create-update runs.
    /// The throw is 1431's `AddInventoryItem` — at 616's add or at 652's, both of
    /// which `Scene.AddInventoryItem` makes — rethrown at
    /// `XInventoryServicesConnector.cs` 847, and nothing between it and 227's call
    /// inside `OnOffered` carries a `try`. The assets 1429 transferred stay
    /// transferred and 1433-1440's removal is unrun. A boolean refusal is
    /// [`Outcome::Refused`] and not this one: 1431 discards its answer and the copy
    /// goes out as [`Outcome::Given`] all the same.
    AddThrew,
    /// 639's `MoveItems` **threw** rather than answered, so the decline ends where
    /// the throw is and 647 never runs: `XInventoryServicesConnector.cs` 500's
    /// `MakeRequest` propagates through 639, which carries no `try` of its own. A
    /// completed call answering `false` is discarded at 639 and 647 runs, which is
    /// [`Outcome::Moved`].
    MoveThrew,
}

/// The region's two attachment arms (Q771): the four handles they need and nothing
/// else, built once at dispatch beside
/// [`super::group_notice_send::GroupNoticeSend`], which reads the same connector and
/// posts through the same frame.
#[derive(Clone)]
pub struct GroupNoticeAttachment {
    groups: GroupsClient,
    frame: Arc<TerrainFrame>,
    /// 624's `GetItem`, 628's `GetFolderForType`, 639's `MoveItems` and the hold's
    /// three calls. `None` is a region with no `[InventoryService]
    /// InventoryServerURI`, which the module doc and the header name.
    inventory: Option<InventoryClient>,
    /// `Permissions.PropagatePermissions()` and `Permissions.BypassPermissions()`,
    /// which 577's give reads through 1270 and 1433. The region resolves both once
    /// at startup and `circuit_dispatch.rs` copies them out here as it does for the
    /// give worker, because `config` moves into the dispatch context further down.
    propagate: bool,
    bypass: bool,
}

impl GroupNoticeAttachment {
    /// The connector, the frame the alerts and the create-updates ride, the inventory
    /// client the reads ask, and the region's two resolved permission values.
    pub fn new(
        groups: GroupsClient,
        frame: Arc<TerrainFrame>,
        inventory: Option<InventoryClient>,
        propagate: bool,
        bypass: bool,
    ) -> Self {
        Self {
            groups,
            frame,
            inventory,
            propagate,
            bypass,
        }
    }

    /// 537's and 591's gate, and the module's: 342-355's head answers a null or
    /// inactive client before either arm runs, and [`GroupsClient::registered`] is
    /// the `m_GroupsModule is null` test every handler in the module makes first. The
    /// post reads this before it takes a place, so a region with notices off starts
    /// no task at all.
    fn enabled(&self) -> bool {
        self.groups.registered() && self.groups.notices_enabled()
    }

    /// The two arms, 535-587 and 589-648, for one inbound post.
    ///
    /// 342-355's head is not here and its three tests are answered before this is
    /// called, as they are for the create path's: `remoteClient == null` is a circuit
    /// with no agent, `!remoteClient.IsActive` is a closed registration, and
    /// `AgentId.IsZero()` is a circuit whose agent never logged in — and
    /// [`ferroan_client::GroupNoticeAttachmentPacket::from_agent`] is the id the
    /// circuit matched against this connection and not a field a sender could put in
    /// the block. `scene == null` at 350-352 is the frame.
    pub async fn on_instant_message(
        &self,
        agent: Uuid,
        packet: &ferroan_client::GroupNoticeAttachmentPacket,
    ) -> Outcome {
        // 537 and 591, the one test both arms open with.
        if !self.enabled() {
            return Outcome::Off;
        }
        // 540 and 594: `UUID noticeID = new UUID(im.imSessionID);`. The circuit
        // decoded the block's session field into this `Uuid` already, and `imSessionID`
        // is a `Guid` the pin wraps rather than re-orders, so the text both arms
        // compare and 560 and 604 ask with is the one the viewer sent.
        let notice_id = packet.notice;
        // 546 and 600.
        if notice_id.is_nil() {
            return Outcome::NoNoticeId;
        }
        if packet.dialog == DIALOG_GROUP_NOTICE_INVENTORY_ACCEPTED {
            self.accept(agent, notice_id, packet.bucket).await
        } else if packet.dialog == DIALOG_GROUP_NOTICE_INVENTORY_DECLINED {
            self.decline(agent, notice_id).await
        } else {
            Outcome::NotADialog
        }
    }

    /// 535-587: the accept.
    async fn accept(&self, agent: Uuid, notice_id: Uuid, bucket: Option<[u8; 16]>) -> Outcome {
        // 548-558: the folder the copy lands in. 548 declares `UUID.Zero` and 551's
        // test — `im.binaryBucket != null && im.binaryBucket.Length >= 16` — is the
        // `Option` the circuit built, so a null or short block leaves 548's zero
        // standing and 577's give resolves the folder at 1398-1421 instead. The pin's
        // `try` around the two statements catches nothing that can throw: `new
        // UUID(byte[], int)` on an array of at least sixteen units does not, so 556-557's
        // debug line and return are unreachable on the pin and have no counterpart
        // here.
        //
        // The order is the pin's: the folder is read before 560's notice, and a viewer
        // whose block names a folder the give will not take is told by the give's
        // refusal and not by an earlier return.
        let folder = bucket.map(Uuid::from_bytes).unwrap_or_default();
        let Some(notice) = self.read_notice(agent, notice_id).await else {
            return Outcome::NoNotice;
        };
        // 570-572: `giver` starts as 571's `new UUID(im.toAgentID)` and 572 overwrites
        // it from the stored owner text. The overwrite is the whole of the statement —
        // `ParseUniversalUserIdentifier` assigns `out giver` on every road — so 571's
        // value decides nothing and the circuit does not carry the field.
        // [`member_agent_id`] is the port of `Util.cs` 3928-4009, which for a
        // 36-character text answers `UUID.TryParse` of it and the zero id for a text
        // that parses as nothing.
        let giver = member_agent_id(&notice.record.attachment_owner_id);
        let Some(inventory) = self.inventory.as_ref() else {
            // The pin's `scene.InventoryService` is never null on a loaded scene, so
            // 577 always has one to call. A Ferroan region naming no
            // `[InventoryService] InventoryServerURI` cannot give, and 580's null
            // branch is what the pin's own throw would not reach: the alert goes out
            // with 576's default text, the one road that string is observable on, and
            // nothing is copied.
            tracing::debug!(
                "ferroan-region: the group notice attachment for notice {notice_id} was not given, this region naming no inventory service"
            );
            self.alert(agent, ALERT_NO_ITEM);
            return Outcome::Refused(ALERT_NO_ITEM.to_owned());
        };
        // 577-578: `scene.GiveInventoryItem(remoteClient.AgentId, giver,
        // notice.noticeData.AttachmentItemID, folderID, out message)`. P5.32's, and
        // the row names it: the four arguments are the arm's own, and the copy, its
        // masks, its folder resolution and its no-copy removal are 1254-1440's and
        // not re-ported here.
        match give_service(
            &self.frame,
            notice.record.attachment_item_id,
            giver,
            agent,
            folder,
            inventory,
            self.propagate,
            self.bypass,
        )
        .await
        {
            // 580-584: the give answered null, `message` holds its refusal text and
            // 582 alerts it non-modally, exactly as `GiveInventoryItem`'s six refusal
            // roads leave it.
            GiveOutcome::Refused(text) => {
                self.alert(agent, &text);
                Outcome::Refused(text)
            }
            // 586: `remoteClient.SendInventoryItemCreateUpdate(itemCopy, 0);`. The
            // two-argument form passes `UUID.Zero` as the transaction and the caller's
            // id as the block's `CallbackID`, and 586 passes no id of its own, so the
            // reply is the zero the pin's own call takes — the same form Q213's copy
            // reply and Q665's accept reply take.
            GiveOutcome::Given(copy) => {
                self.create_update(agent, &to_inv_item(&copy));
                Outcome::Given {
                    item: copy.id,
                    folder: copy.folder,
                }
            }
            // 577's give threw, so `message` is null and unexamined and 580's null is
            // never answered: no alert at 582-584 and no create-update at 586. The
            // give's own store already logged the throw, so this arm adds no line of
            // its own and spends the job silent.
            GiveOutcome::AddThrew => Outcome::AddThrew,
            GiveOutcome::FolderGiven(_) | GiveOutcome::FolderHalted { .. } => {
                tracing::error!(
                    "ferroan-region: the group notice give for notice {notice_id} answered a folder outcome, which give_service does not answer; the viewer is told nothing"
                );
                Outcome::GiveStopped
            }
        }
    }

    /// 589-648: the decline.
    async fn decline(&self, agent: Uuid, notice_id: Uuid) -> Outcome {
        // 602: `UUID remoteAgentID = remoteClient.AgentId;`, which 604, 624 and 628
        // all read. It is the same id 354's `remoteAgentIDstr` is the text of, and the
        // two are compared at 635 against one stored text.
        let Some(notice) = self.read_notice(agent, notice_id).await else {
            return Outcome::NoNotice;
        };
        // 613-617: the notice must carry an attachment whose owner is a real id.
        // `giver` is 613's stored owner **text** here and not 572's parsed uuid — the
        // decline arm never parses it, and 616 compares the text against
        // `UUID.ZeroString` — so a notice whose owner is the zero id's text is refused.
        let owner = &notice.record.attachment_owner_id;
        let attachment = notice.record.attachment_item_id;
        if attachment.is_nil() || owner.is_empty() || owner == UUID_ZERO_TEXT {
            return Outcome::NoAttachment;
        }
        let Some(inventory) = self.inventory.as_ref() else {
            // As the accept's: 624 has no service to ask, the pin's call would throw
            // out of the handler, and 626's null return is the nearer road.
            tracing::debug!(
                "ferroan-region: the group notice attachment decline for notice {notice_id} read no item, this region naming no inventory service"
            );
            return Outcome::NoItem;
        };
        // 624-626: `scene.InventoryService.GetItem(remoteAgentID, attachmentUUID)`.
        // The principal is the decliner and not the notice's owner, so this reads the
        // item out of the **decliner's** inventory: with the hold in place the stored
        // id is the group's copy, which is not in the decliner's inventory and answers
        // null, and it is only the sender's own item — the `?? item` fallback — that a
        // decline can find. That is the pin's shape and not a divergence: 613 reads
        // the owner and 624 does not use it to read.
        let item = match inventory.get_item(agent, attachment).await {
            Ok(Some(item)) => item,
            Ok(None) => return Outcome::NoItem,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the group notice attachment decline read for {agent} failed: {error}; the pin's connector answers null"
                );
                return Outcome::NoItem;
            }
        };
        // 628-633: `GetFolderForType(remoteAgentID, FolderType.Trash)`. The connector
        // catches nothing in 190-199, so a body the reader cannot parse is an error
        // here and 631's debug line and the return are what the pin's throw would
        // leave.
        let trash = match inventory.folder_for_type(agent, FOLDER_TYPE_TRASH).await {
            Ok(Some(folder)) => folder,
            Ok(None) => {
                tracing::debug!(
                    "ferroan-region: failed to find a trash folder for {agent}, as GroupsModule.cs 628-633 does"
                );
                return Outcome::NoTrash;
            }
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: the trash folder read for {agent} failed: {error}; GroupsModule.cs 628-633 logs and returns"
                );
                return Outcome::NoTrash;
            }
        };
        // 632 and 636: two silent returns, in the pin's own order. The item is already in
        // the trash, or the decliner is the attachment's own owner and cannot trash it
        // by declining their own notice.
        if item.folder == trash.id {
            return Outcome::AlreadyTrashed;
        }
        if agent.to_string() == *owner {
            return Outcome::OwnAttachment;
        }
        // 638-639: `itemCopy.Folder = trash.ID;` then `MoveItems(itemCopy.Owner, new
        // List<InventoryItemBase>() { itemCopy });`. The principal is the **item's**
        // owner and not the decliner, which for an item read out of the decliner's own
        // inventory is the same id and for anything else is the pin's own choice. The
        // answer is discarded at 639 — the pin assigns nothing — so a false is logged
        // here and the arm goes on to 647, which is what the pin does. A **throw** is
        // not an answer and ends the arm: 500's `MakeRequest` propagates through 639,
        // which carries no `try` of its own, and 647 is behind it.
        match inventory
            .move_items(item.owner, &[(item.id, trash.id)])
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                tracing::warn!(
                    "ferroan-region: the move of group notice attachment {} to the trash for {agent} was refused; GroupsModule.cs 639 discards the answer and 647 runs either way",
                    item.id
                );
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the move of group notice attachment {} to the trash for {agent} failed: {error}; GroupsModule.cs 639 throws and 647 never runs",
                    item.id
                );
                return Outcome::MoveThrew;
            }
        }
        // 641-645's `if (itemCopy == null)` is dead: the local was null-checked at 625
        // and reassigned nowhere, so 644's return is unreachable on the pin and is not
        // ported.
        // 647: the create-update, whose folder is the trash 638 put on the item.
        let mut moved = item;
        moved.folder = trash.id;
        self.create_update(agent, &moved);
        Outcome::Moved {
            item: moved.id,
            folder: trash.id,
        }
    }

    /// 560-567 and 604-611, the read both arms open with and the one neither gives the
    /// viewer anything for. [`GroupsClient::group_notice`] carries no permission test
    /// at all, so the requesting agent rides to the wire on the remote arm and is read
    /// by nothing on the local one; a connector failure is logged and answered with
    /// the pin's null, 560 and 604 having no `try` of their own.
    async fn read_notice(&self, agent: Uuid, notice: Uuid) -> Option<NoticeInfo> {
        match self.groups.group_notice(agent, notice).await {
            Ok(notice) => notice,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: the group notice read for {agent} and notice {notice} failed: {error}; GroupsModule.cs 561 and 605 log under m_debugEnabled and return"
                );
                None
            }
        }
    }

    /// 586's and 647's `SendInventoryItemCreateUpdate(itemCopy, 0)`, through the
    /// frame's one channel and at an address the poster names rather than one the
    /// frame resolves off the row. Both sites send to `remoteClient` — the viewer
    /// whose dialog was answered — so the packet's seat and its `AgentData.AgentID`
    /// are the acceptor's or the decliner's, while the row it carries keeps the
    /// `OwnerID` the service holds and `create_update_packet` writes into
    /// `inventory_data`. The create, buy, take and ops callers post one off a row
    /// they did not just read and keep the resolving door. The frame seats the packet
    /// either way, so a stopped frame drops it with its own line — a failure mode the
    /// pin does not have, and the reason the failure is logged and not returned.
    fn create_update(&self, agent: Uuid, item: &InvItem) {
        let reply = create_update_item(item);
        if let Err(error) = self.frame.inventory_create_update_to(agent, reply) {
            tracing::warn!(
                "ferroan-region: the create-update reply for item {} was not posted: {error}",
                item.id
            );
        }
    }

    fn alert(&self, agent: Uuid, text: &str) {
        if let Err(error) = self
            .frame
            .viewer_alert(agent, ViewerAlert::Dialog(text.to_owned(), false))
        {
            tracing::warn!(
                "ferroan-region: the group notice attachment alert for {agent} was not queued: {error}"
            );
        }
    }
}

/// A region with no connector or with notices off spends no place and answers `Ready`
/// at once, which is 537's and 591's return and the module's unregistered-connector
/// case, exactly as the create path's post answers 429-430's. A post that cannot get
/// a place answers the same and reports the bound, as the create path's does.
pub fn group_notice_attachment_post(
    attachments: &GroupNoticeAttachment,
    posts: &Arc<Semaphore>,
    agent: Uuid,
    packet: ferroan_client::GroupNoticeAttachmentPacket,
) -> SceneAnswer {
    if !attachments.enabled() {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let Ok(place) = posts.clone().try_acquire_owned() else {
        // The create path's ceiling and its route, and not a second figure of this
        // module's: the three dialogs are one handler on the pin's one job queue, so
        // the bound is one count of that handler's posts and the readout names one
        // route.
        ferroan_diag::drop_bound(
            ferroan_diag::REGION_GROUP_NOTICE_POSTS,
            ferroan_diag::Kind::Hard,
            super::group_notice_send::MAX_NOTICE_POSTS as u64,
            (super::group_notice_send::MAX_NOTICE_POSTS + 1) as u64,
            super::group_notice_send::ROUTE_POSTS,
        );
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    };
    // One part, for the same reason the create path's is: the pin's two arms are
    // `void` and the two things they send the viewer travel this client's feed from
    // the frame, so the part carries the arms' end and nothing else. The channel is
    // bounded at the one part the driver can leave, so it never waits for room and no
    // readout is due.
    let (parts, answers) = mpsc::channel(1);
    let (hold_release, hold) = WriteHold::channel();
    // The mark is taken here and not inside the driver, as the create path's is: the
    // worker's Parts branch polls the gone arm first, and a circuit that goes between
    // the job being taken and the driver's first poll must find the arm marked.
    hold_release.begin();
    let attachments = attachments.clone();
    let driver = attachment_arm(parts, attachments, place, agent, packet, hold_release);
    SceneAnswer::parts_holding_writes(driver, answers, hold)
}

/// The driver behind [`group_notice_attachment_post`]: the arm's work, then the place
/// back, then the one part, then the hold given up. The pin's action runs the give or
/// the move to its end with no cancellation point inside it (`JobEngine.cs` 225, 246),
/// and this driver is what the circuit's worker waits on when the viewer's circuit
/// goes: the hold is released after the work and not before, so a copy is never left
/// half-given and a move never left half-made. The place goes back before the part, as
/// the create path's driver does.
async fn attachment_arm(
    parts: mpsc::Sender<SceneResult>,
    attachments: GroupNoticeAttachment,
    place: OwnedSemaphorePermit,
    agent: Uuid,
    packet: ferroan_client::GroupNoticeAttachmentPacket,
    hold: WriteHoldRelease,
) {
    let _outcome = attachments.on_instant_message(agent, &packet).await;
    drop(place);
    let _ = parts.send(Ok(SceneReply::Applied)).await;
    hold.release();
}
