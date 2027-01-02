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
//     (the InventoryOffered arm 161-271, and OnNewClient 125-129)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (GiveInventoryItem 1188-1191 and 1206-1444, AddInventoryItem 614-672,
//      GiveInventoryFolder 1446-1590 with the deny set 1446-1455)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendInstantMessage 1167-1256, SendBulkUpdateInventoryItem 2855-2859,
//      SendAlertMessage 3186-3223)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (SendBulkUpdateInventoryItem 466-516)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! One inventory item given to a recipient in the region (Q625, P5.32).
//!
//! A viewer offers an item with an `ImprovedInstantMessage` whose dialog is
//! `InventoryOffered` (4) and whose binary bucket is the asset type byte
//! followed by the 16 bytes of the item id. The module reads the bucket,
//! refuses a link, asks the scene for a copy of the item into the recipient's
//! inventory, tells the recipient's viewer with a bulk inventory update, and
//! then sends the recipient the same instant message with a rewritten bucket
//! and session id naming that copy. The copy is in the recipient's inventory
//! before the message goes out, so it is not lost when they are offline.
//!
//! This module holds the decisions and the two encodings. The inventory
//! service calls are the region's give worker's (`give_drive.rs`), because the
//! frame thread does no I/O: [`plan_offer`] is pure, [`copy_item`] is pure
//! once the worker has the item, and [`bulk_update_element`] and
//! [`instant_message`] turn the result into the bytes the recipient's viewer
//! reads.
//!
//! The folder branch of the same arm (178-215, `GiveInventoryFolder`) is
//! P5.33 (Q626): a folder bucket plans [`Offer::Folder`] with the folder id
//! at offset 1 and the bucket's extra 17-byte id chunks (190-195), the zero
//! folder id plans [`Offer::ZeroFolder`], and the worker's folder give
//! (`crates/ferroan-region/src/give_drive.rs`) copies the folder, gives the
//! named items through [`copy_item`], walks the copy for the recipient's
//! bulk-update packets and posts the answer through [`GiveOutcome`]. A
//! recipient outside the region needs the region instant-message sender
//! (P4.30, P5.35). Q666 closes that branch: the copy is already stored, so
//! [`off_region_message`] hands it to
//! [`crate::instant_message::OffRegionSendDoor`] and the giver is alerted
//! [`OFF_REGION_SAVED`] only when the module's callback answers false. With no
//! door installed the frame sends nothing and alerts nothing, which is the
//! pin's `m_TransferModule != null` guard at 263.

use crate::instant_message::OutboundMessage;
use ferroan_diag::{
    Action, Hit, IM_VIEWER_MESSAGE_BYTES, IM_VIEWER_NAME_BYTES, INVENTORY_GIVE_ELEMENT_TEXT, Kind,
    hit,
};
use ferroan_protocol::msgs::ImprovedInstantMessage;
use ferroan_protocol::msgs::improved_instant_message::{AgentData, MessageBlock};
use ferroan_types::{
    PERM_COPY, PERM_EXPORT, PERM_FOLDED_EXPORT, PERM_FOLDED_MASK, PERM_FOLDING_SHIFT, PERM_MODIFY,
    PERM_MOVE, PERM_TRANSFER,
};
use std::collections::HashSet;
use uuid::Uuid;

/// `InstantMessageDialog.InventoryOffered`, read from the OpenMetaverse build
/// Tranquillity ships (`fixtures/give/cases.json`, the `enums` block).
pub const DIALOG_INVENTORY_OFFERED: u8 = 4;

/// `InstantMessageDialog.TaskInventoryOffered`, read from the same block as
/// [`DIALOG_INVENTORY_OFFERED`] (`fixtures/give/cases.json`, the `enums` block,
/// which also names it 9). `InventoryTransferModule.OnGridInstantMessage` 472's
/// case (Q907).
pub const DIALOG_TASK_INVENTORY_OFFERED: u8 = 9;

/// `im.binaryBucket.Length < 17` (163): a shorter bucket returns and sends
/// nothing.
pub const BUCKET_MIN: usize = 17;

/// The rewritten bucket `im.binaryBucket = new byte[17]` (250-252) holds: the
/// asset type byte and the copy id.
pub const BUCKET_REWRITTEN: usize = 17;

/// `AssetType.Folder`.
pub const ASSET_TYPE_FOLDER: i8 = 8;
/// `AssetType.Link`.
pub const ASSET_TYPE_LINK: i8 = 24;
/// `AssetType.LinkFolder`.
pub const ASSET_TYPE_LINK_FOLDER: i8 = 25;

/// The module's own refusal, `SendAgentAlertMessage` at 174.
pub const REFUSE_LINK: &str = "Can't give a link. Nothing given.";
/// The module's own refusal, at 221.
pub const REFUSE_NO_ITEM: &str = "Can't find item to give. Nothing given.";
/// `CanTransferUserInventory`'s refusal, `Scene.Inventory.cs` 1213.
pub const REFUSE_NOT_ALLOWED: &str = "Not allowed to transfer this item.";
/// `Scene.Inventory.cs` 1228.
pub const REFUSE_LINKS: &str = "inventory links not supported.";
/// `Scene.Inventory.cs` 1237.
pub const REFUSE_OWNER: &str = "Sender did not match item owner.";
/// `Scene.Inventory.cs` 1248.
pub const REFUSE_TRANSFER: &str = "Item doesn't have the Transfer permission.";
/// `Scene.Inventory.cs` 1418.
pub const REFUSE_NO_FOLDER: &str = "Can't find a folder to add the item to.";
/// The module's folder refusal, `SendAgentAlertMessage` at 183 (the bucket's
/// zero folder id) and at 204 (the scene answering null: a missing folder, a
/// system folder type, or no root for the recipient).
pub const REFUSE_NO_FOLDER_GIVE: &str = "Can't find folder to give. Nothing given.";

/// The giver's alert when the off-region send fails (Q666):
/// `InventoryTransferModule.cs` 268 at Pin10, inside the callback the module's
/// own off-region branch installs at 265-269. It reaches the giver through
/// `client.SendAlertMessage`, which is `LLClientView.cs` 3186-3223 and builds an
/// `AlertMessage` packet with an empty `AlertInfo` on the task throttle — so it
/// carries no `/`, unlike the `AgentAlertMessage` the refusals above use
/// (3232-3240). The frame sends it as [`AvatarPacket::Alert`] for that reason
/// (`crates/ferroan-scene/src/avatars.rs`), and not as `AgentAlert`.
///
/// The text is the pin's literal, alert and all: it says the inventory has been
/// saved, which holds because the copy was stored at 230 and 200 before the
/// branch and is not undone by a failed send.
pub const OFF_REGION_SAVED: &str = "User not online. Inventory has been saved";

/// One bucket chunk: the asset type byte and the 16 id bytes (163, 190-195
/// and 250-252). The rewritten bucket is one chunk, [`BUCKET_REWRITTEN`].
pub const BUCKET_CHUNK: usize = 17;

/// `FolderType.Root` — the same number as `AssetType.Folder` (8), which is
/// why a folder's own type and a bucket's asset type are different fields of
/// different enums and only the folder's type meets [`DENY_GIVE_FOLDER_TYPES`].
pub const FOLDER_TYPE_ROOT: i32 = 8;
/// `FolderType.Trash` (14).
pub const FOLDER_TYPE_TRASH: i32 = 14;
/// `FolderType.LostAndFound` (16).
pub const FOLDER_TYPE_LOST_AND_FOUND: i32 = 16;
/// `FolderType.CurrentOutfit` (46).
pub const FOLDER_TYPE_CURRENT_OUTFIT: i32 = 46;
/// `FolderType.Inbox` (50).
pub const FOLDER_TYPE_INBOX: i32 = 50;
/// `FolderType.Outbox` (51).
pub const FOLDER_TYPE_OUTBOX: i32 = 51;
/// `FolderType.Suitcase` (100).
pub const FOLDER_TYPE_SUITCASE: i32 = 100;

/// `denyGiveFolderTypes` (`Scene.Inventory.cs` 1446-1455): the seven folder
/// types a give refuses, as the `short` members the pin's `HashSet<short>`
/// holds. `InventoryFolderBase.Type` is a `short` the connector parses with
/// `short.Parse` (`XInventoryServicesConnector.cs` 720), so the comparison is
/// over the stored short; [`DENY_GIVE_FOLDER_TYPES`] is the same set over the
/// `i32` the inventory client carries, and every member is inside the short
/// range. A folder of one of these types answers null from
/// `GiveInventoryFolder` (1539-1543, 1481-1485) and the module alerts
/// [`REFUSE_NO_FOLDER_GIVE`] (204).
pub const DENY_GIVE_FOLDER_TYPES: [i32; 7] = [
    FOLDER_TYPE_ROOT,
    FOLDER_TYPE_TRASH,
    FOLDER_TYPE_LOST_AND_FOUND,
    FOLDER_TYPE_CURRENT_OUTFIT,
    FOLDER_TYPE_INBOX,
    FOLDER_TYPE_OUTBOX,
    FOLDER_TYPE_SUITCASE,
];

/// Whether `GiveInventoryFolder` refuses this folder type (1539, 1481).
pub fn denied_give_folder_type(type_code: i32) -> bool {
    DENY_GIVE_FOLDER_TYPES.contains(&type_code)
}

/// `string.Format("Item not found: {0}.", itemId)` (`Scene.Inventory.cs`
/// 1222): the uuid's hyphenated text, as `UUID.ToString()` writes it.
pub fn refuse_item_not_found(item_id: Uuid) -> String {
    format!("Item not found: {item_id}.")
}

/// `FolderType`'s defined members, as the `sbyte` an `AssetType` casts to.
/// `Enum.IsDefined(typeof(FolderType), (sbyte)item.AssetType)` (1401) admits
/// only these, and a type outside the set skips the folder lookup and goes
/// straight to the root.
const FOLDER_TYPES: [i8; 31] = [
    0, 1, 2, 3, 5, 6, 7, 8, 10, 13, 14, 15, 16, 20, 21, 23, 26, 45, 46, 47, 48, 49, 50, 51, 52, 53,
    54, 56, 57, 100, -1,
];

/// Whether `Scene.Inventory.cs` 1401 asks for a folder of this asset type.
pub fn folder_type_defined(asset_type: i8) -> bool {
    FOLDER_TYPES.contains(&asset_type)
}

/// What the module's `InventoryOffered` arm decides before it reads the
/// inventory service (161-244).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// `im.binaryBucket.Length < 17` (163-164): the module returns. Nothing
    /// is sent and nothing is copied.
    Short,
    /// A link or a link folder asset type (172-176): the alert, nothing
    /// copied.
    Link,
    /// A folder asset type with a folder id (178-215): the folder branch,
    /// with the id set the module builds from the bucket (187-195).
    Folder(FolderOffer),
    /// A folder asset type whose bucket names the zero folder id (180-185):
    /// the alert, nothing copied and no service read.
    ZeroFolder,
    /// A zero item id (219-223): the alert, nothing copied.
    ZeroItem,
    /// An item, with the id the bucket names at offset 1.
    Item(Uuid),
}

/// The folder branch's reading of the bucket (178-195).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderOffer {
    /// `new UUID(im.binaryBucket, 1)` (180), the folder to give.
    pub folder_id: Uuid,
    /// The module's `ids` dictionary keys (187-195): the folder id itself
    /// plus every extra chunk's id. The dictionary's values — the chunk's
    /// asset type byte — are never read; `GiveInventoryFolder` only calls
    /// `Remove` (1536, 1567, 1575), so this is the same membership set. The
    /// bucket is bounded by the protocol's 256 KiB decoded-packet ceiling:
    /// `(262144 - 17) / 17` = 15,419 extra chunks at the most, so this set
    /// holds 15,420 ids with the folder itself.
    pub ids: HashSet<Uuid>,
}

/// The bucket's decision, `InventoryTransferModule.cs` 163-223.
///
/// `(AssetType)im.binaryBucket[0]` casts the byte to the `sbyte`-backed enum,
/// so a byte above 127 reads as a negative type and matches none of the three
/// the arm names.
pub fn plan_offer(bucket: &[u8]) -> Offer {
    if bucket.len() < BUCKET_MIN {
        return Offer::Short;
    }
    let asset_type = bucket[0] as i8;
    if asset_type == ASSET_TYPE_LINK || asset_type == ASSET_TYPE_LINK_FOLDER {
        return Offer::Link;
    }
    if asset_type == ASSET_TYPE_FOLDER {
        return plan_folder_offer(bucket);
    }
    // `new UUID(im.binaryBucket, 1)` reads the sixteen bytes at offset 1, in
    // the hyphenated text's own order.
    let mut raw = [0u8; 16];
    raw.copy_from_slice(&bucket[1..BUCKET_MIN]);
    let item_id = Uuid::from_bytes(raw);
    if item_id.is_nil() {
        Offer::ZeroItem
    } else {
        Offer::Item(item_id)
    }
}

/// The folder branch's bucket reading (178-195): the folder id at offset 1,
/// zero answering [`Offer::ZeroFolder`], and the extra 17-byte id chunks the
/// `Length >= 34 && Length % 17 == 0` gate (190) admits. Each admitted chunk
/// holds an asset type byte the pin stores as the dictionary's value and never
/// reads, and the id at `i + 1` (194); the loop runs `i` from 17 to
/// `Length - 17` inclusive, so a bucket whose length is not a whole number of
/// chunks — or shorter than two — contributes none, and the folder alone is
/// in the set.
fn plan_folder_offer(bucket: &[u8]) -> Offer {
    // 180: `new UUID(im.binaryBucket, 1)`.
    let mut raw = [0u8; 16];
    raw.copy_from_slice(&bucket[1..BUCKET_MIN]);
    let folder_id = Uuid::from_bytes(raw);
    if folder_id.is_nil() {
        // 181-185: the alert, before any service read.
        return Offer::ZeroFolder;
    }
    // 187-188: `ids[folderID] = assetType` — the folder itself is in the set,
    // and 1536 removes it before the give starts.
    let mut ids = HashSet::with_capacity(bucket.len() / BUCKET_CHUNK + 1);
    ids.insert(folder_id);
    // 190-195: the extra chunks.
    if bucket.len() >= BUCKET_CHUNK * 2 && bucket.len().is_multiple_of(BUCKET_CHUNK) {
        let mut at = BUCKET_CHUNK;
        while at + BUCKET_CHUNK <= bucket.len() {
            let mut raw = [0u8; 16];
            raw.copy_from_slice(&bucket[at + 1..at + BUCKET_CHUNK]);
            ids.insert(Uuid::from_bytes(raw));
            at += BUCKET_CHUNK;
        }
    }
    Offer::Folder(FolderOffer { folder_id, ids })
}

/// The item `GiveInventoryItem` reads (`Scene.Inventory.cs` 1217-1268): the
/// fields the copy carries over and the five masks it propagates.
///
/// The source's own creation date is not one of them. The copy is a
/// `new InventoryItemBase` object initialiser (1254-1268) that never assigns
/// `CreationDate`, so it keeps the field initialiser's value, `(int)(DateTime.UtcNow
/// - new DateTime(1970, 1, 1)).TotalSeconds` (`InventoryItemBase.cs` 391) — the second the copy was
/// built. `fixtures/give/cases.json` records `creationDateIsNow` true and
/// `creationDateFromSource` false for every giving case, which is what pins
/// that reading; [`CopyInput::creation_date`] is the worker's stamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiveSource {
    pub asset_id: Uuid,
    pub name: String,
    pub description: String,
    /// `item.AssetType`, as the service stores it.
    pub asset_type: i32,
    /// `item.InvType`.
    pub inv_type: i32,
    pub current_permissions: u32,
    pub next_permissions: u32,
    pub everyone_permissions: u32,
    pub base_permissions: u32,
    pub group_permissions: u32,
    pub flags: u32,
    pub creator_id: String,
    pub creator_data: String,
    pub owner: Uuid,
    /// 1267's `ExperienceID = item.ExperienceID`: the link the sender's item
    /// carries and the copy takes with it.
    pub experience_id: Uuid,
}

/// The copy `GiveInventoryItem` writes (1254-1268) and the service stores.
/// `folder` is the zero uuid until the worker resolves it, and `group_id`,
/// `group_owned`, `sale_price` and `sale_type` are the cleared values of
/// 1424-1427. `experience_id` is 1267's, which none of those four clears.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiveCopy {
    pub id: Uuid,
    pub owner: Uuid,
    pub asset_id: Uuid,
    pub name: String,
    pub description: String,
    pub asset_type: i32,
    pub inv_type: i32,
    pub folder: Uuid,
    pub flags: u32,
    pub creator_id: String,
    pub creator_data: String,
    pub base_permissions: u32,
    pub current_permissions: u32,
    pub next_permissions: u32,
    pub everyone_permissions: u32,
    pub group_permissions: u32,
    pub group_id: Uuid,
    pub group_owned: bool,
    pub sale_price: i32,
    /// `InventoryItemBase.SaleType` is a `byte` (`InventoryItemBase.cs` 345).
    pub sale_type: u8,
    pub creation_date: i32,
    /// 1267's `ExperienceID = item.ExperienceID`, the one field of the
    /// initialiser the copy takes off the sender's item and 1424-1427 leaves.
    pub experience_id: Uuid,
}

/// `Permissions.PropagatePermissions() && recipient != senderId` (1270).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyInput {
    pub recipient: Uuid,
    pub sender: Uuid,
    /// `recipientFolderId`, zero for this row: the module calls the four
    /// argument overload (1188-1191).
    pub folder: Uuid,
    pub propagate: bool,
    pub bypass: bool,
    /// The new id, `UUID.Random()` (1259). The worker draws it so a refused
    /// copy never consumes one.
    pub id: Uuid,
    /// The copy's creation date, the unix second the worker built it at —
    /// `InventoryItemBase.cs` 391's field initialiser, which the object
    /// initialiser at 1254-1268 never overwrites.
    pub creation_date: i32,
}

/// The checks of 1211-1251 and the masks of 1270-1396, with the sale and
/// group fields of 1424-1427 and the experience link of 1267. The folder is left
/// as [`CopyInput::folder`]; the worker resolves it and then stores the copy.
///
/// `Err(text)` is one of the refusal strings the module alerts to the sender.
pub fn copy_item(item: &GiveSource, input: &CopyInput) -> Result<GiveCopy, String> {
    // 1211: CanTransferUserInventory. No module on a stock region subscribes
    // OnTransferUserInventory (only the Hypergrid inventory access module
    // does), so the check admits; Ferroan has no Hypergrid module either.
    // 1217-1224 and 1232-1239 are the worker's: it holds the item and the
    // sender.
    // 1226: `item.AssetType == (int)AssetType.Link || item.AssetType ==
    // (int)AssetType.LinkFolder`. The item's own `int` against the enum's, with
    // no cast of the item's value, so the comparison is over the whole `i32` and
    // an asset type outside the enum's range — the service's column is an int and
    // nothing validates it — is copied rather than refused. Narrowing to `i8`
    // belongs only where the pin casts: `(sbyte)item.AssetType` at 1401 for the
    // folder type and at `EventQueueGetHandlers.cs` 501 and 507 for the element's
    // Type and its CRC, which [`bulk_update_element`] does below.
    if item.asset_type == i32::from(ASSET_TYPE_LINK)
        || item.asset_type == i32::from(ASSET_TYPE_LINK_FOLDER)
    {
        return Err(REFUSE_LINKS.to_owned());
    }
    if item.owner != input.sender {
        return Err(REFUSE_OWNER.to_owned());
    }
    if !input.bypass && item.current_permissions & PERM_TRANSFER == 0 {
        return Err(REFUSE_TRANSFER.to_owned());
    }

    let mut copy = GiveCopy {
        id: input.id,
        owner: input.recipient,
        asset_id: item.asset_id,
        name: item.name.clone(),
        description: item.description.clone(),
        asset_type: item.asset_type,
        inv_type: item.inv_type,
        folder: input.folder,
        flags: item.flags,
        creator_id: item.creator_id.clone(),
        creator_data: item.creator_data.clone(),
        base_permissions: 0,
        current_permissions: 0,
        next_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: 0,
        sale_type: 0,
        creation_date: input.creation_date,
        // 1267: `ExperienceID = item.ExperienceID`.
        experience_id: item.experience_id,
    };

    if input.propagate && input.recipient != input.sender {
        // 1286-1289: the bits the mask does not touch.
        let perms_mask = !(PERM_COPY | PERM_TRANSFER | PERM_MODIFY | PERM_EXPORT);
        // 1293-1296: the next perms reduced to the three relevant bits.
        let mut next_perms =
            perms_mask | (item.next_permissions & (PERM_COPY | PERM_TRANSFER | PERM_MODIFY));
        // 1304-1305: no mod, no copy, no trans is an error or a messed up
        // item; assume transfer, as SL does.
        if next_perms == perms_mask {
            next_perms |= PERM_TRANSFER;
        }
        // 1315-1317.
        let mut base_perms = item.base_permissions | PERM_MOVE;
        let mut owner_perms = item.current_permissions;
        // 1339-1361: an object whose folded perms are set takes the folded
        // mask, and a mod root stays mod.
        let mut folded = (item.current_permissions & PERM_FOLDED_MASK) << PERM_FOLDING_SHIFT;
        if folded != 0 && item.inv_type == crate::take::INV_TYPE_OBJECT {
            folded |= perms_mask;
            let is_root_mod = item.current_permissions & PERM_MODIFY != 0;
            owner_perms &= folded;
            base_perms &= folded;
            if is_root_mod {
                owner_perms |= PERM_MODIFY;
                base_perms |= PERM_MODIFY;
            }
        }
        // 1364-1367.
        owner_perms &= next_perms;
        base_perms &= next_perms;
        base_perms &= !PERM_FOLDED_MASK;
        base_perms |= ((base_perms >> PERM_FOLDING_SHIFT) & 7)
            | if base_perms & PERM_EXPORT != 0 {
                PERM_FOLDED_EXPORT
            } else {
                0
            };
        copy.base_permissions = base_perms;
        copy.current_permissions = owner_perms;
        // 1372-1376: the slam bit is set and the five overwrite options are
        // cleared, so a recipient who changes them before rezzing is not
        // overridden. `ObjectSlamPerm` is the bit the element carries; nothing
        // mirrors it beside that.
        copy.flags |= crate::take::ITEM_FLAG_SLAM_PERM;
        copy.flags &= !OVERWRITE_FLAGS;
        // 1378-1387.
        copy.next_permissions = item.next_permissions;
        copy.everyone_permissions = item.everyone_permissions & next_perms;
        copy.group_permissions = 0;
    } else {
        // 1391-1395.
        copy.current_permissions = item.current_permissions;
        copy.next_permissions = item.next_permissions;
        copy.everyone_permissions = item.everyone_permissions & item.next_permissions;
        copy.group_permissions = item.group_permissions & item.next_permissions;
        copy.base_permissions = item.base_permissions;
    }

    // 1424-1427.
    copy.group_id = Uuid::nil();
    copy.group_owned = false;
    copy.sale_price = 0;
    copy.sale_type = 0;
    Ok(copy)
}

/// `InventoryItemFlags.ObjectOverwriteBase | ObjectOverwriteOwner |
/// ObjectOverwriteGroup | ObjectOverwriteEveryone |
/// ObjectOverwriteNextOwner` (1376): 65536 | 131072 | 262144 | 524288 |
/// 1048576, each read from the pin's own enum in `fixtures/give/cases.json`'s
/// `enums.inventoryItemFlags` block.
const OVERWRITE_FLAGS: u32 = 0x001f_0000;

/// Whether `GiveInventoryItem` removes the source after the copy is stored
/// (1433-1440): a source whose current permissions lack `Copy`, and
/// permissions not bypassed. The pin reads the **source** item's masks, not
/// the copy's, and deletes by the sender's own principal.
pub fn removes_source(item: &GiveSource, bypass: bool) -> bool {
    !bypass && item.current_permissions & PERM_COPY == 0
}

/// `EventQueueGetHandlers.cs` 477's raw folder element. The pin appends a
/// literal here instead of the encoder's own calls, so the spaces before its
/// two closing brackets and its `-1` type are part of what the recipient's
/// viewer reads, and the zero folder id is written out in full — which is not
/// what [`uuid_element`] writes for a nil id. `fixtures/give/cases.json`'s
/// recorded element carries it verbatim.
const FOLDER_DATA_ELEMENT: &str = concat!(
    "<key>FolderData</key><array><map>",
    "<key>FolderID</key><uuid>00000000-0000-0000-0000-000000000000</uuid>",
    "<key>Name</key><string></string>",
    "<key>ParentID</key><uuid>00000000-0000-0000-0000-000000000000</uuid >",
    "<key>Type</key ><integer>-1</integer>",
    "</map ></array>",
);

/// The bulk update one grid inventory offer owes its recipient
/// (Q907, `InventoryTransferModule.OnGridInstantMessage` 451 and 461), in the two
/// shapes `LLClientView.SendBulkUpdateInventory` 2843-2853 splits an
/// `InventoryNodeBase` into.
///
/// The two arms are not alternatives the caller picks between for convenience:
/// they are the pin's own two branches, and an item and a folder reach the
/// recipient by different doors. `SendBulkUpdateInventoryItem` 2855-2859 hands the
/// row to `IEventQueue.SendBulkUpdateInventoryItem` (`EventQueueGetHandlers.cs`
/// 466-516), which queues one LLSD element on the agent's own queue, and that is
/// [`bulk_update_element`]'s output. `SendBulkUpdateInventoryFolder` 2693-2719
/// walks the folder recursively and sends `BulkUpdateInventory` packets out through
/// the circuit, which is [`crate::iar::folder_packets`]'s output and
/// [`crate::iar::LoadedNode`]'s walk.
#[derive(Clone, Debug)]
pub enum OfferUpdate {
    /// `SendBulkUpdateInventoryItem` 2855-2859: one element, already encoded, for
    /// the recipient's event queue.
    Element(Vec<u8>),
    /// `SendBulkUpdateInventoryFolder` 2693-2719: the walk's packets, all carrying
    /// one transaction id, seated on the recipient's feed.
    Packets(Vec<ferroan_protocol::msgs::BulkUpdateInventory>),
}

/// `SendBulkUpdateInventoryItem` (`EventQueueGetHandlers.cs` 466-516): the
/// element the recipient's viewer is queued, byte for byte as the pin writes
/// it. `agent` is the recipient's own agent id, because
/// `LLClientView.SendBulkUpdateInventoryItem` (2855-2859) hands the item to the
/// queue with `m_agentId` — the viewer this packet belongs to — and a null
/// transaction id, which 474 replaces with `UUID.Random()`. The envelope is
/// `StartEvent` (48-56) and `EndEventToBytes` (68-73), two closed maps.
///
/// The element is appended text and never parsed or re-encoded, but its two
/// text fields are escaped by the encoder ([`escaped`]) and cut by the holder
/// ([`element_text`]); the item keeps the full text, and so does the copy the
/// service stores.
pub fn bulk_update_element(agent: Uuid, transaction: Uuid, copy: &GiveCopy) -> String {
    let creator = creator_uuid(&copy.creator_id);
    let crc = crate::create_update::inventory_crc(
        copy.inv_type as i8,
        copy.asset_type as i8,
        copy.asset_id,
        copy.group_id,
        copy.owner,
        creator,
        copy.id,
        copy.folder,
        crate::create_update::BULK_FULL_MASK_PERMISSIONS,
    );
    let mut element = String::new();
    element.push_str("<map><key>message</key><string>BulkUpdateInventory</string>");
    element.push_str("<key>body</key><map>");
    element.push_str("<key>AgentData</key><array><map>");
    element.push_str(&uuid_element("AgentID", agent));
    element.push_str(&uuid_element("TransactionID", transaction));
    element.push_str("</map></array>");
    element.push_str(FOLDER_DATA_ELEMENT);
    element.push_str("<key>ItemData</key><array><map>");
    element.push_str(&uuid_element("ItemID", copy.id));
    element.push_str(&uuid_element("AssetID", copy.asset_id));
    element.push_str(&uuid_element("CreatorID", creator));
    element.push_str(&binary_element("BaseMask", copy.base_permissions));
    element.push_str(&integer_element(
        "CreationDate",
        i64::from(copy.creation_date),
    ));
    element.push_str(&string_element(
        "Description",
        &element_text(&copy.description),
    ));
    element.push_str(&binary_element("EveryoneMask", copy.everyone_permissions));
    element.push_str(&uuid_element("FolderID", copy.folder));
    element.push_str(&integer_element("InvType", i64::from(copy.inv_type as i8)));
    element.push_str(&string_element("Name", &element_text(&copy.name)));
    element.push_str(&binary_element("NextOwnerMask", copy.next_permissions));
    element.push_str(&uuid_element("GroupID", copy.group_id));
    element.push_str(&binary_element("GroupMask", copy.group_permissions));
    element.push_str(&boolean_element("GroupOwned", copy.group_owned));
    element.push_str(&uuid_element("OwnerID", copy.owner));
    element.push_str(&binary_element("OwnerMask", copy.current_permissions));
    element.push_str(&integer_element("SalePrice", i64::from(copy.sale_price)));
    element.push_str(&integer_element("SaleType", i64::from(copy.sale_type)));
    element.push_str(&integer_element("Type", i64::from(copy.asset_type as i8)));
    element.push_str(&binary_element("CallbackID", 0));
    element.push_str(&binary_element(
        "Flags",
        copy.flags & crate::create_update::WIRE_FLAGS_MASK,
    ));
    element.push_str(&binary_element("CRC", crc));
    element.push_str("</map></array></map></map>");
    element
}

/// `item.CreatorIdAsUuid` (`InventoryItemBase.cs` 95-104): `UUID.TryParse` of
/// the creator id text, which leaves the zero uuid when the text does not
/// parse. The inventory client keeps the same text the service stored.
///
/// `objects::omv_uuid` is that `TryParse` — the frame reader's own copy, which
/// `viewer_environment` no longer carries — and it is used rather than
/// `Uuid::parse_str` because the two do not accept the same strings. The
/// pinned `OpenMetaverse.Types` was probed over 22 candidate texts: it takes
/// the hyphenated and the 32-digit form, in either case, with spaces trimmed
/// from either end, and refuses braces, a `urn:uuid:` prefix, a tab, a
/// 33- or 35-character run and a non-hex digit — `UUID.Zero` for each.
/// `Uuid::parse_str` alone takes the braced and `urn:uuid:`-wrapped hyphenated
/// form — the one place the two part, the compact forms being refused by both —
/// and the creator id is text the service supplies (`crates/ferroan-region/src/inventory.rs`
/// 423 reads the `CreatorId` field), so the difference is reachable and lands
/// in the element's `CreatorID` field and in the CRC over it.
fn creator_uuid(creator_id: &str) -> Uuid {
    crate::objects::omv_uuid(creator_id)
}

/// `LLSDxmlEncode2.AddElem(string, UUID, osUTF8)`: a nil id writes an empty
/// element and any other writes its hyphenated text. The recording carries
/// both — `GroupID` as `<uuid />` and `OwnerID` in full.
pub(crate) fn uuid_element(name: &str, id: Uuid) -> String {
    if id.is_nil() {
        format!("<key>{name}</key><uuid />")
    } else {
        format!("<key>{name}</key><uuid>{id}</uuid>")
    }
}

/// `AddElem(string, uint, osUTF8)`: four bytes, most significant first, in
/// base64. `CallbackID` at zero is `AAAAAA==`, four zero bytes and not one, and
/// the recorded `CRC` is its own value's four bytes.
pub(crate) fn binary_element(name: &str, value: u32) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    format!(
        "<key>{name}</key><binary>{}</binary>",
        STANDARD.encode(value.to_be_bytes())
    )
}

/// `AddElem` over the integer overloads (`int` for `CreationDate` and
/// `SalePrice`, `byte` for `SaleType`, `sbyte` for `InvType` and `Type`): zero
/// writes an empty element and any other value its decimal text. The recording
/// carries both — `SalePrice` and `SaleType` as `<integer />` and `Type` as
/// `<integer>6</integer>`. A negative `Type` or `InvType` is reachable and is
/// written as C# writes it: the digits of the negative number. The item's type
/// arrives as an `int` nothing validates and the element narrows it with an
/// `as i8` cast, so a type whose low byte has its high bit set narrows to a
/// negative sbyte; `given-negative-type` offers 255 and the pin's own element
/// records `<integer>-1</integer>`, which is the case that keeps this honest.
pub(crate) fn integer_element(name: &str, value: i64) -> String {
    if value == 0 {
        format!("<key>{name}</key><integer />")
    } else {
        format!("<key>{name}</key><integer>{value}</integer>")
    }
}

/// `AddElem(string, bool, osUTF8)`. `GroupOwned` is always false here — 1425
/// clears it before the element is built — so the recording carries only the
/// zero form, `<boolean>0</boolean>`.
pub(crate) fn boolean_element(name: &str, value: bool) -> String {
    format!(
        "<key>{name}</key><boolean>{}</boolean>",
        if value { 1 } else { 0 }
    )
}

/// `AddElem(string, string, osUTF8)`, and the two `osUTF8` holders passed as
/// the value. The text is escaped by the encoder, and the cut of
/// [`element_text`] happens before the escaping, so a character that would
/// widen past the maximum is gone before `&amp;` is written for it.
pub(crate) fn string_element(name: &str, text: &str) -> String {
    format!("<key>{name}</key><string>{}</string>", escaped(text))
}

/// The five XML pre-defined entities and nothing else.
/// `fixtures/give/cases.json`'s `given-xml-text` and `given-escape-text`
/// record `&`, `<`, `>`, `"` and `'` replaced, and a tab, a line feed, a
/// carriage return, the control character U+0001 and a CDATA end written as
/// they are — `]]>` becomes `]]&gt;`, the `]]` untouched. A raw carriage
/// return and a raw control byte are not valid XML and are not repaired here,
/// because the pin hands them to the viewer as they are.
///
/// The pin applies it in both encoder overloads, so the placement writer's
/// text fields escape through it too (`crate::placement::text_element`).
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// `new osUTF8(item.Name, 255)` and `new osUTF8(item.Description, 255)`
/// (478-479): the text cut to 255 bytes of UTF-8 and no further, with no
/// terminator. A character that does not fit ends the cut, so a two-byte
/// character leaves 254 bytes and a three-byte one leaves exactly 255
/// (`fixtures/give/cases.json`, `given-wide-name`). `given-mixed-name` puts a
/// three-byte character after 127 two-byte ones and a run of one-byte ones
/// behind it, and the recording stops at 254: the cut ends at the character
/// that does not fit and does not carry on to a narrower one.
fn element_text(text: &str) -> String {
    if text.len() <= ELEMENT_TEXT_MAX {
        return text.to_owned();
    }
    let mut out = String::with_capacity(ELEMENT_TEXT_MAX);
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > ELEMENT_TEXT_MAX {
            hit(&Hit {
                id: INVENTORY_GIVE_ELEMENT_TEXT,
                kind: Kind::Hard,
                configured: ELEMENT_TEXT_MAX as u64,
                observed: u64::try_from(text.len()).unwrap_or(u64::MAX),
                action: Action::Truncate,
                route: "give",
                agent_id: None,
            });
            break;
        }
        out.push_str(encoded);
    }
    out
}

/// `new osUTF8(text, 255)`'s byte maximum (477-478).
const ELEMENT_TEXT_MAX: usize = 255;

/// One admitted offer, as the region's give worker takes it.
#[derive(Clone, Debug)]
pub struct GiveJob {
    pub offer: InventoryOffer,
    /// `(AssetType)im.binaryBucket[0]` — the byte the packet carried, which
    /// 251 writes back into the rewritten bucket. The frame reads it where
    /// [`plan_offer`] has admitted the bucket, so it is always at least
    /// [`BUCKET_REWRITTEN`] bytes long there, and [`instant_message`] takes the
    /// byte from here rather than from the bucket, which the offer does not
    /// carry.
    pub asset_type: u8,
    /// What the bucket named: an item, or a folder with the module's id set.
    pub target: GiveTarget,
    /// `GridInstantMessage`'s `addTimestamp` stamp, the unix second the frame
    /// took when it admitted the offer (`GridInstantMessage.cs` 101-102). The
    /// packet's own `MessageBlock.Timestamp` is never read, so this is the only
    /// timestamp the recipient's message carries.
    pub timestamp: u32,
}

/// What the admitted bucket named (178-244): the module's item branch reads
/// one id, its folder branch reads the folder and the module's id set.
#[derive(Clone, Debug, PartialEq)]
pub enum GiveTarget {
    /// The item branch (216-244): the id the bucket names at offset 1, which
    /// the worker reads from the service.
    Item(Uuid),
    /// The folder branch (178-215).
    Folder(FolderTarget),
}

/// The folder branch's job half (178-200).
#[derive(Clone, Debug, PartialEq)]
pub struct FolderTarget {
    /// The folder to give, the bucket's id at offset 1 (180).
    pub folder_id: Uuid,
    /// The module's `ids` dictionary keys (187-195), [`FolderOffer::ids`]:
    /// the folder id itself plus every extra chunk's id. The worker removes
    /// each id from it as the give consumes it (1536, 1567, 1575).
    pub ids: HashSet<Uuid>,
}

/// The worker's answer, posted back to the frame.
#[derive(Clone, Debug)]
pub enum GiveOutcome {
    /// A refusal text the module alerts to the sender (232-236).
    Refused(String),
    /// The copy the service stored, with the folder it landed in.
    Given(GiveCopy),
    /// 1431's `AddInventoryItem` **threw** rather than answered, so the pin
    /// leaves `GiveInventoryItem` with the copy built, the assets transferred at
    /// 1429 and 1433-1440's removal unrun. The connector rethrows at
    /// `XInventoryServicesConnector.cs` 847 and neither 616's call nor 1431's
    /// carries a `try`, so the throw escapes 227's call inside `OnOffered`,
    /// which has none either: no alert (232-236), no bulk update (238-239) and
    /// no message (245-257). A boolean refusal is not this one — it still
    /// follows 625-650's fallback rules, 1431 discards its answer and the copy
    /// goes out as [`GiveOutcome::Given`] all the same.
    AddThrew,
    /// A folder the give created (1589), with the bulk walk's packets (213)
    /// and the per-item refusals the give alerted to the sender (1512, 1578).
    FolderGiven(FolderGiven),
    /// A folder give the pin's throw stopped: the per-item refusal alerts the
    /// give raised on the way (1512, 1578) — the pin had already sent them
    /// when the throw came — and nothing else. No packet and no message
    /// follow, because the throw skips 208-257; the copies stored before the
    /// stop stay in the service.
    FolderHalted { alerts: Vec<String> },
}

/// The folder branch's answer (200-214).
#[derive(Clone, Debug)]
pub struct FolderGiven {
    /// The folder copy the service stored (1557-1560). The rewritten bucket
    /// and the session id name its id (208-209, 251-252).
    pub folder: FolderCopy,
    /// `SendBulkUpdateInventory(folderCopy)` (213): the walk's packets, every
    /// one carrying the recipient's agent id and one transaction the pin drew
    /// for the walk (2696). Empty when the frame cannot see the recipient at
    /// walk time — the pin's single presence read (211) becomes a query the
    /// frame answers when the walk runs, not when the offer is admitted — and
    /// the copy is stored and the message still names it in that case. A walk
    /// refusal or a walk ceiling does not empty the packets: it halts the
    /// job, and the drive posts only the refusal alerts the give carried
    /// out with it.
    pub packets: Vec<ferroan_protocol::msgs::BulkUpdateInventory>,
    /// The per-item refusals the give alerted to the sender (1512, 1578), in
    /// the order the give made them. They precede the walk and the message,
    /// because they happen inside `GiveInventoryFolder` (200), before both.
    pub alerts: Vec<String>,
}

/// The folder copy `GiveInventoryFolder` builds (1557-1559):
/// `new(newFolderId, folder.Name, recipientId, folder.Type,
/// recipientParentFolderId, folder.Version)`. `type_` is the pin's `short`
/// `InventoryFolderBase.Type`; `version` the pin's `ushort` `Version`, carried
/// here as the `i32` the inventory client holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderCopy {
    /// `UUID.Random()` (1557), the copy's new id.
    pub id: Uuid,
    /// The recipient's root folder (1545-1555): the module passes
    /// `UUID.Zero` (200), so the copy lands under the recipient's root.
    pub parent: Uuid,
    /// `folder.Type` (1559), the source folder's own type — a given folder
    /// keeps the type it had, which is why the deny set (1539) refuses the
    /// system types rather than rewriting them.
    pub type_: i16,
    /// `folder.Name` (1559).
    pub name: String,
    /// `folder.Version` (1559).
    pub version: i32,
}

/// The packet-derived half of [`InventoryOffer`], as the circuit decoded it.
///
/// The frame adds the three fields a viewer's packet cannot carry: the
/// authenticated agent the circuit already checked, and the region's own
/// `ParentEstateID` and `RegionID`. The packet's `MessageBlock` also carries
/// both of those, and the pin never reads them — `HandlerImprovedInstantMessage`
/// builds the message from the scene (`LLClientView.cs` 9135-9147) — so they
/// are not here either.
///
/// `bucket` is the packet's `BinaryBucket` as decoded. Its size is bounded by
/// `MAX_ZERO_EXPANSION`, the 256 KiB cap `ferroan-protocol` puts on a decoded
/// packet, and not by the 4096-byte datagram bound: `parse_packet` checks the
/// datagram's own length and then expands zero runs, so one 4096-byte packet can
/// decode to sixty-four times that and any field inside it can be that large.
/// This row reads at most [`BUCKET_MIN`] bytes of it; the folder branch of the
/// same arm (P5.33, Q626) walks the rest, so nothing here cuts it shorter.
#[derive(Clone, Debug)]
pub struct OfferPacket {
    pub recipient: Uuid,
    pub from_name: String,
    pub message: String,
    pub position: [f32; 3],
    pub from_group: bool,
    pub bucket: Vec<u8>,
}

/// What the frame planned from the bucket, and the offer the worker answers.
///
/// Three fields the packet carries are dropped, because the pin drops them too.
/// `MessageBlock.ID` is the viewer's own session id, and
/// `InventoryTransferModule.cs` 243 replaces `im.imSessionID` with the copy's
/// before anything reads it. `MessageBlock.Offline` is a boolean the module
/// overwrites with 0 at 256 and 262 in both branches. `MessageBlock.Timestamp`
/// is never read: `HandlerImprovedInstantMessage` builds the message with
/// `addTimestamp` true (`LLClientView.cs` 9135-9148), so
/// `GridInstantMessage.cs` 101-102 stamps it with the current second —
/// [`GiveJob::timestamp`], which the frame takes when it admits the offer.
///
/// A fourth, the packet's `BinaryBucket`, is dropped for a different reason:
/// the frame reads it on the frame thread and nowhere else. `plan_offer`
/// decides from it there, and [`GiveJob::asset_type`] and [`GiveJob::item_id`]
/// record what the decision was, so nothing downstream reads the bucket —
/// `instant_message` rebuilds it from the copy's id and the asset type at
/// 251-252. An offer then waits in a queue bounded by `crate::frame::GIVE_JOBS`,
/// sixteen jobs, and a decoded packet can carry up to 256 KiB, so keeping a
/// field no reader has would keep up to a whole packet per queued offer for
/// nothing. [`OfferPacket`] holds the bucket for the frame thread's own use.
#[derive(Clone, Debug)]
pub struct InventoryOffer {
    /// The circuit's authenticated agent. `HandlerImprovedInstantMessage`
    /// (`LLClientView.cs` 9126-9149) builds the message from the packet's own
    /// `AgentData.AgentID`, and the circuit's `NeedValidateIDs` check has
    /// already refused a packet whose id is not the session's, so the two are
    /// one value here.
    pub sender: Uuid,
    pub recipient: Uuid,
    pub from_name: String,
    pub message: String,
    pub position: [f32; 3],
    pub from_group: bool,
}

/// `SendInstantMessage` (1167-1256) for the recipient: the message the module
/// rewrote at 243-257, with the session id and the bucket naming the copy.
///
/// `region_id` and `parent_estate_id` are the region's own, which the pin's
/// `GridInstantMessage` constructor reads off the scene (96-99). The frame
/// hands them over when it builds the message, not when it admits the offer:
/// the two cannot change between, and the frame thread that admits an offer
/// does not hold the scene's copy.
///
/// `EstateSettings.m_ParentEstateID`'s field initialiser
/// (`EstateSettings.cs` 80): 1. Nothing on the region side assigns it — no
/// estate read carries a parent column, and no module writes the field — so a
/// stock region's outgoing instant message carries 1 and not 0. Ferroan's
/// estate access (`EstateAccess`) carries no parent id either, so this is the
/// value the frame installs and the only one it can.
pub const DEFAULT_PARENT_ESTATE_ID: u32 = 1;

/// `im.imSessionID == UUID.Zero` is not reachable here — the module has just
/// assigned the copy id (209 and 243) — so the written session id is always
/// the copy's. For the folder branch the copy is the new folder (208-209),
/// which is why this takes the id rather than the item copy: both branches
/// rewrite the bucket with the asset type byte and the copy's id (250-252).
///
/// The rewritten bucket's first byte is [`GiveJob::asset_type`], read at the
/// gate, so no caller can hand this function a bucket too short to index on
/// the frame thread.
pub fn instant_message(
    job: &GiveJob,
    copy_id: Uuid,
    region_id: Uuid,
    parent_estate_id: u32,
) -> ImprovedInstantMessage {
    let offer = &job.offer;
    let mut bucket = vec![0u8; BUCKET_REWRITTEN];
    // 251: `(byte)assetType`, the byte the packet carried back.
    bucket[0] = job.asset_type;
    // 252: `copyID.ToBytes(im.binaryBucket, 1)`.
    bucket[1..].copy_from_slice(copy_id.as_bytes());

    ImprovedInstantMessage {
        agent_data: AgentData {
            agent_id: offer.sender,
            // `LLClientView.cs` 1183: `UUID.Zero.ToBytes(data, 26)`, the session id of the
            // agent block is always zero on this packet.
            session_id: Uuid::nil(),
        },
        message_block: MessageBlock {
            from_group: offer.from_group,
            to_agent_id: offer.recipient,
            parent_estate_id,
            region_id,
            position: glam::Vec3::from(offer.position),
            // 256 and 262: the module writes 0 in both branches, so a message
            // the viewer marked offline still arrives as online.
            offline: 0,
            dialog: DIALOG_INVENTORY_OFFERED,
            id: copy_id,
            timestamp: job.timestamp,
            from_agent_name: text_field(&offer.from_name, NAME_MAX, IM_VIEWER_NAME_BYTES),
            message: text_field(&offer.message, MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES),
            binary_bucket: bucket,
        },
        estate_block: Default::default(),
        omitted_trailing_blocks: 0,
    }
}

/// The message the off-region branch hands the region's transfer module
/// (Q666, `InventoryTransferModule.cs` 260-271).
///
/// The pin hands over the `GridInstantMessage` the viewer sent, with the
/// session id rewritten to the copy's (243 for the item, 209 for the folder),
/// the bucket rewritten to the asset type byte and the copy's id (250-252) and
/// `offline` set to 0 in both branches (256 and 262).
/// [`crate::instant_message::OutboundMessage`] is that same type field for
/// field, so the region's `MessageTransfer` reads the hand-off unchanged and
/// the row adds no second sender.
///
/// The text fields are the offer's own and are **not** cut here, which is the
/// one place this builder differs from [`instant_message`]: that one encodes the
/// viewer's packet and cuts the name and the message to their destinations
/// (963-964), while the wire's `GridInstantMessage` carries what the viewer
/// sent and the region's own `check_outbound` bounds it, reporting a cap through
/// its own limit id rather than cutting silently. A give whose text crossed
/// either cap therefore answers [`crate::instant_message::DoorError::Bound`],
/// the `Err` arm, which runs no callback at all, and the giver is not alerted,
/// because the pin's module bounds nothing and so has no callback to answer.
pub fn off_region_message(
    job: &GiveJob,
    copy_id: Uuid,
    region_id: Uuid,
    parent_estate_id: u32,
) -> OutboundMessage {
    let offer = &job.offer;
    let mut bucket = vec![0u8; BUCKET_REWRITTEN];
    // 251: `(byte)assetType`, the byte the packet carried back.
    bucket[0] = job.asset_type;
    // 252: `copyID.ToBytes(im.binaryBucket, 1)`.
    bucket[1..].copy_from_slice(copy_id.as_bytes());
    OutboundMessage {
        from_agent_id: offer.sender,
        from_agent_name: offer.from_name.clone(),
        to_agent_id: offer.recipient,
        dialog: DIALOG_INVENTORY_OFFERED,
        from_group: offer.from_group,
        message: offer.message.clone(),
        // 243 and 209: the copy's own id, and not the session the packet came in
        // with. The module assigns it before the branch, so it is never the
        // packet's.
        im_session_id: copy_id,
        // 256 and 262: both branches write 0, so a message the viewer marked
        // offline still reaches the transfer module as online.
        offline: 0,
        position: offer.position,
        binary_bucket: bucket,
        parent_estate_id,
        region_id,
        timestamp: job.timestamp,
    }
}

/// `Util.osUTF8Getbytes` destination for the sender name, terminator
/// included (`LLClientView.cs` 1206). The instant-message door (Q847) cuts the
/// same field of the same packet through [`text_field_with_route`].
pub(crate) const NAME_MAX: usize = 255;
/// The same for the message, at 1024 (1211).
pub(crate) const MESSAGE_MAX: usize = 1024;

/// `Util.osUTF8Getbytes(text, dst, max, true)`: the text cut to `max - 1` bytes
/// of UTF-8, a character that does not fit ending the cut, and one NUL appended
/// to a non-empty field whose last written byte is not already a NUL. The
/// length the packet carries counts that NUL, and an empty text writes nothing
/// at all.
///
/// The two call sites are `LLClientView.cs` 1206 (name, 255) and 1211
/// (message, 1024). Both take the position overload (`Util.cs` 2974), which
/// returns 0 for an empty source and otherwise reaches the `char*` body at
/// 2991-3070 through the plain overload at 2958; `dstlen = maxdstlen - 1` at
/// 2993 is the `max - 1` above and 3063-3067 the terminator rule.
/// `fixtures/give/cases.json`'s `text` block records what that body returns for
/// eleven inputs at both destinations, and
/// `replay::the_recorded_text_cuts_are_the_pinned_encoders` compares this
/// function against it byte for byte.
///
/// A NUL inside the text is not the end of it: the encoder copies a `\0`
/// character as the byte it is, and only skips the extra terminator when the
/// last byte copied is already one. A lone surrogate, which C#'s `string` can
/// hold and Rust's cannot, is skipped by the encoder's own pair handling; the
/// inventory client's text is already valid UTF-8 by the time it reaches here.
fn text_field(text: &str, max: usize, limit: &'static str) -> Vec<u8> {
    text_field_with_route(text, max, limit, "give")
}

/// [`text_field`] with the reporting route left to the caller. The give's own
/// four call sites are the two above and the two at 1378-1379; the
/// instant-message door (Q847) cuts the name and the message of an outgoing
/// viewer packet through the same conversion, under the same two limit ids and
/// on a route of its own, so the readout names the caller and not the packet.
pub(crate) fn text_field_with_route(
    text: &str,
    max: usize,
    limit: &'static str,
    route: &'static str,
) -> Vec<u8> {
    if text.is_empty() || max == 0 {
        return Vec::new();
    }
    let room = max - 1;
    let mut out = Vec::new();
    let mut cut = false;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > room {
            cut = true;
            break;
        }
        out.extend_from_slice(encoded.as_bytes());
    }
    if cut {
        hit(&Hit {
            id: limit,
            kind: Kind::Hard,
            configured: max as u64,
            observed: u64::try_from(text.len()).unwrap_or(u64::MAX),
            action: Action::Truncate,
            route,
            agent_id: None,
        });
    }
    if out.is_empty() || out.last() == Some(&0) {
        return out;
    }
    out.push(0);
    out
}

// ---------------------------------------------------------------------------
// Q665 (P5.34): accept and decline — the module's other three arms
// ---------------------------------------------------------------------------

/// `InstantMessageDialog.InventoryAccepted`, read from the OpenMetaverse build
/// Tranquillity ships (`fixtures/give/cases.json`, the `enums` block, extended
/// by Q665 with the four task dialogs).
pub const DIALOG_INVENTORY_ACCEPTED: u8 = 5;
/// `InstantMessageDialog.InventoryDeclined`.
pub const DIALOG_INVENTORY_DECLINED: u8 = 6;
/// `InstantMessageDialog.TaskInventoryAccepted`.
pub const DIALOG_TASK_INVENTORY_ACCEPTED: u8 = 10;
/// `InstantMessageDialog.TaskInventoryDeclined`.
pub const DIALOG_TASK_INVENTORY_DECLINED: u8 = 11;

/// The decline's first refusal, `SendAgentAlertMessage` at 351: the
/// principal's `GetFolderForType(agentID, FolderType.Trash)` answered null.
pub const TRASH_NOT_FOUND: &str = "Trash folder not found";
/// The decline's second refusal, at 358: `im.imSessionID` is the zero uuid, so
/// the copy the offer named cannot be found.
pub const ITEM_OR_FOLDER_NOT_FOUND: &str = "Item or folder not found";

/// `im.binaryBucket == null || im.binaryBucket.Length < 16` (296-297): a
/// shorter task-accept bucket returns and moves nothing.
pub const TASK_BUCKET_MIN: usize = 16;

/// The circuit-decoded accept or decline message (Q665), as
/// `HandlerImprovedInstantMessage` (`LLClientView.cs` 9126-9149) builds the
/// `GridInstantMessage` the module's arms read.
///
/// The acceptor is not here: the circuit's `NeedValidateIDs` check has already
/// refused a packet whose `AgentData.AgentID` is not the session's, so the
/// acceptor is the authenticated agent the circuit posts the packet as, as
/// [`InventoryOffer::sender`] is, and [`TerrainFrame::response_item`] adds it
/// (`crates/ferroan-scene/src/frame.rs`). `giver` is `MessageBlock.ToAgentID`:
/// the accept and decline messages are addressed back to the offer's sender,
/// which is who the module forwards them to (283, 392).
///
/// `bucket` is the packet's `BinaryBucket` as decoded, bounded by the same
/// 256 KiB decoded-packet ceiling [`OfferPacket::bucket`] carries. The task
/// accept reads its first sixteen bytes as the destination folder (300); the
/// decline's forward hands the whole thing to the giver unchanged (392). The
/// frame reads it on the frame thread and the job carries it no further than
/// the forward needs.
#[derive(Clone, Debug)]
pub struct ResponsePacket {
    /// `MessageBlock.ToAgentID` — the offer's giver and the forward's address.
    pub giver: Uuid,
    /// `MessageBlock.Dialog`, one of the four above.
    pub dialog: u8,
    /// `Util.FieldToString(MessageBlock.FromAgentName)` (9132), as the
    /// circuit decodes it for [`OfferPacket::from_name`].
    pub from_name: String,
    /// `Utils.BytesToString(MessageBlock.Message)` (9133).
    pub message: String,
    /// `MessageBlock.Position`.
    pub position: [f32; 3],
    /// `MessageBlock.FromGroup`.
    pub from_group: bool,
    /// `MessageBlock.Offline != 0` (`LLClientView.cs` 9143), the pin's handler
    /// reading the byte as the `bool` its constructor takes and that constructor
    /// writing 1 or 0 (`GridInstantMessage.cs` 88-91) — so this is 0 or 1 and
    /// never the viewer's raw byte, which the encoder's `im.offline` write
    /// (1193) would then carry. The offer's rewrite forces 0 (256, 262).
    pub offline: u8,
    /// `MessageBlock.ID` — the session id, which the offer's message set to
    /// the copy's id (243) and the viewer echoes back.
    pub session: Uuid,
    /// `MessageBlock.BinaryBucket`, as decoded.
    pub bucket: Vec<u8>,
}

/// What the module's three arms decide before they read the inventory service
/// (274-401). The accept arm reads no service at all — its
/// `IInventoryService invService = scene.InventoryService` (279) is assigned
/// and never used — so [`Response::Accept`] is the frame's to forward at once.
/// The decline and the task accept each read the service, so they wait on the
/// region's response worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    /// `InventoryAccepted` with a zero session id (276-278): the module
    /// returns. Nothing is forwarded and nothing moves.
    AcceptZero,
    /// `InventoryAccepted` (280-290): forward the message to the giver, and
    /// leave the copy where it was put. No second copy, no service read.
    Accept,
    /// `InventoryDeclined` or `TaskInventoryDeclined` (344-401): move the copy
    /// to Trash. `user` is the arm's own forward test, `im.dialog ==
    /// InstantMessageDeclined` (387): only the user decline forwards, and the
    /// task decline shares the trash move and does not.
    Decline { user: bool },
    /// `TaskInventoryAccepted` with a bucket shorter than sixteen bytes or a
    /// zero destination folder id (296-301): the module returns. The comment
    /// at 300 keeps the old code's reading that a zero folder id is not a
    /// valid destination.
    TaskSkip,
    /// `TaskInventoryAccepted` (303-341): move the copy the session id names
    /// into the destination folder the bucket names. No message back.
    TaskMove { destination: Uuid },
    /// A dialog the module's `switch` falls through to its `default: break`
    /// (402-404): nothing happens. The circuit posts only the four dialogs
    /// above, so this is unreachable in practice.
    Unhandled,
}

/// The bucket's decision for the four dialogs, `InventoryTransferModule.cs`
/// 274-341. A dialog the circuit does not post reaches the module's
/// `default: break` (402-404) and does nothing; [`Response::Unhandled`] is
/// that fall-through, unreachable because the circuit gates on the four.
pub fn plan_response(packet: &ResponsePacket) -> Response {
    match packet.dialog {
        DIALOG_INVENTORY_ACCEPTED => {
            if packet.session.is_nil() {
                Response::AcceptZero
            } else {
                Response::Accept
            }
        }
        DIALOG_INVENTORY_DECLINED => Response::Decline { user: true },
        DIALOG_TASK_INVENTORY_DECLINED => Response::Decline { user: false },
        DIALOG_TASK_INVENTORY_ACCEPTED => {
            if packet.bucket.len() < TASK_BUCKET_MIN {
                return Response::TaskSkip;
            }
            // 300: `new UUID(im.binaryBucket, 0)` — the sixteen bytes at
            // offset 0, in the hyphenated text's own order.
            let mut raw = [0u8; 16];
            raw.copy_from_slice(&packet.bucket[..TASK_BUCKET_MIN]);
            let destination = Uuid::from_bytes(raw);
            if destination.is_nil() {
                Response::TaskSkip
            } else {
                Response::TaskMove { destination }
            }
        }
        _ => Response::Unhandled,
    }
}

/// The one dialog [`plan_response`] does not name, the module's
/// `default: break` (402-404). The circuit posts only the four dialogs above,
/// so this is unreachable in practice and the frame treats it as nothing.
impl Response {
    /// Whether the arm is one the frame can settle without the service: the
    /// accept's forward (280-290) and both returns (276-278, 296-301).
    pub fn is_pure(&self) -> bool {
        matches!(
            self,
            Response::AcceptZero | Response::Accept | Response::TaskSkip | Response::Unhandled
        )
    }
}

/// The forward's fields, as [`response_message`] rebuilds the message the
/// module hands the giver (283, 392). The session id and the dialog are the
/// job's, not these; the timestamp is the second the message was admitted,
/// which is when `HandlerImprovedInstantMessage` stamped the pin's own
/// `GridInstantMessage` (`GridInstantMessage.cs` 101-102, `addTimestamp` true).
#[derive(Clone, Debug)]
pub struct ForwardMessage {
    pub from_name: String,
    pub message: String,
    pub position: [f32; 3],
    pub from_group: bool,
    pub offline: u8,
    /// The packet's bucket, forwarded unchanged. Empty for the declines a
    /// viewer sends without one; the encoder's `var2` writes at most the
    /// wire's 65,535 bytes, as the pin's own u16 length prefix does.
    pub bucket: Vec<u8>,
    pub timestamp: u32,
}

/// One admitted decline or task accept, as the region's response worker takes
/// it (Q665). The accept never queues — [`Response::Accept`] is the frame's to
/// forward at once — so a job is always a dialog the worker moves.
#[derive(Clone, Debug)]
pub struct ResponseJob {
    /// The acceptor: the inventory reads and the move's writes are theirs, and
    /// their viewer is owed the move's packets and the decline's alerts.
    pub actor: Uuid,
    /// The giver, the forward's address (388-392).
    pub giver: Uuid,
    /// The dialog: [`DIALOG_INVENTORY_DECLINED`],
    /// [`DIALOG_TASK_INVENTORY_DECLINED`] or
    /// [`DIALOG_TASK_INVENTORY_ACCEPTED`].
    pub dialog: u8,
    /// `im.imSessionID` — the copy's id, which the offer's message named (243)
    /// and the viewer echoed back. Zero reaches the worker only for a decline,
    /// which alerts [`ITEM_OR_FOLDER_NOT_FOUND`] after the trash read (355).
    pub session: Uuid,
    /// The task accept's destination folder (300), read from the bucket at
    /// plan time. `None` for a decline, whose destination is the Trash folder
    /// the worker reads (348).
    pub destination: Option<Uuid>,
    /// The forward a user decline owes (387-399), `None` for a task decline
    /// and a task accept, which forward nothing. The frame builds it for every
    /// user decline; whether the giver is a presence there (388), as the pin's
    /// `scene.GetScenePresence(new UUID(im.toAgentID))` decides, is settled
    /// when the frame delivers it.
    pub forward: Option<ForwardMessage>,
}

/// The worker's answer, posted back to the frame.
#[derive(Clone, Debug)]
pub enum ResponseOutcome {
    /// A refusal the module alerts to the acceptor (351, 358): the trash is
    /// missing, or the session id is zero. The alert ends the arm — no move
    /// and no forward, as the pin's `return` does.
    Alert(String),
    /// The move the arm made, as the packets the acceptor's viewer is owed:
    /// the item's `SendInventoryItemCreateUpdate(item, 0)` (371, 325) and/or
    /// the folder's `SendBulkUpdateInventory(folder, folder.ID)` walk (384,
    /// 339). Both empty when the item or folder was already in place, or is
    /// missing — the pin sends nothing then — and a user decline still
    /// forwards, because the forward (387) sits outside both branches.
    Moved {
        /// `SendInventoryItemCreateUpdate`'s item, with the folder the move
        /// put it in; `None` when the item branch did not move or send.
        create_update: Option<crate::create_update::CreateUpdateItem>,
        /// The folder branch's bulk walk, each packet already carrying the
        /// acceptor's agent id and the transaction the pin passed
        /// (`folder.ID`, 384, 339). Empty unless the folder branch ran.
        bulk: Vec<ferroan_protocol::msgs::BulkUpdateInventory>,
    },
    /// The folder branch's move ran but its delivery stopped: the bulk walk hit
    /// a collection the service refused, which is the pin's null dereference at
    /// `LLClientView.cs` 2738 throwing out of the module. The packets and the
    /// forward are skipped, as the pin's throw skips 384-399; the move the
    /// service already took (`MoveFolder`, 382) stays with the acceptor.
    Stopped,
}

/// `SendInstantMessage` (`LLClientView.cs` 1167-1256) for a forwarded accept
/// or user decline: the message the module hands the giver unchanged.
///
/// This is the same encoding [`instant_message`] writes for the offer's
/// recipient, with the arms' own differences: the dialog is the message's own
/// (5 or 6, not the rewritten 4), the session id is the one the packet carried
/// (the copy's id, never zero on a forward — 276-278 and 355-359 return
/// before one), the offline byte is the viewer's and not forced to 0, and the
/// bucket is the packet's and not a rewrite. `AgentData`'s session id is zero
/// (1183) and the agent id is the acceptor's, who sent the message.
///
/// The session-id branch at 1195-1199 — `(fromAgentID ^ toAgentID)` when the
/// session id is zero — is unreachable on a forward: both arms return on a
/// zero session id before they forward. The four estate bytes are the
/// commented-out block at 1244-1247, which [`instant_message`] leaves to the
/// packet's own default [`EstateBlock`](ferroan_protocol::msgs::improved_instant_message::EstateBlock)
/// and `omitted_trailing_blocks`.
pub fn response_message(
    job: &ResponseJob,
    forward: &ForwardMessage,
    region_id: Uuid,
    parent_estate_id: u32,
) -> ImprovedInstantMessage {
    let mut bucket = forward.bucket.clone();
    // The encoder's var2 truncates at the wire's u16 length; the pin writes
    // the same truncated length and copies the whole bucket (1232-1238), so a
    // bucket past 65,535 bytes is malformed on the pin and cut here. Nothing
    // a viewer's accept or decline carries approaches it.
    bucket.truncate(usize::from(u16::MAX));
    ImprovedInstantMessage {
        agent_data: AgentData {
            agent_id: job.actor,
            session_id: Uuid::nil(),
        },
        message_block: MessageBlock {
            from_group: forward.from_group,
            to_agent_id: job.giver,
            parent_estate_id,
            region_id,
            position: glam::Vec3::from(forward.position),
            offline: forward.offline,
            dialog: job.dialog,
            id: job.session,
            timestamp: forward.timestamp,
            from_agent_name: text_field(&forward.from_name, NAME_MAX, IM_VIEWER_NAME_BYTES),
            message: text_field(&forward.message, MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES),
            binary_bucket: bucket,
        },
        estate_block: Default::default(),
        omitted_trailing_blocks: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> GiveSource {
        GiveSource {
            asset_id: Uuid::from_u128(0x41),
            name: "Given Item".to_owned(),
            description: "a description".to_owned(),
            asset_type: 6,
            inv_type: 6,
            current_permissions: 0x0009_e000,
            next_permissions: PERM_MOVE | PERM_TRANSFER,
            everyone_permissions: 0,
            base_permissions: 0x0009_e000,
            group_permissions: 0,
            flags: 0,
            creator_id: Uuid::from_u128(4).to_string(),
            creator_data: String::new(),
            owner: Uuid::from_u128(1),
            experience_id: Uuid::nil(),
        }
    }

    fn input() -> CopyInput {
        CopyInput {
            recipient: Uuid::from_u128(2),
            sender: Uuid::from_u128(1),
            folder: Uuid::nil(),
            propagate: true,
            bypass: false,
            id: Uuid::from_u128(0x100),
            creation_date: 1_700_000_000,
        }
    }

    #[test]
    fn a_short_bucket_returns_and_a_link_is_refused() {
        assert_eq!(plan_offer(&[]), Offer::Short);
        assert_eq!(plan_offer(&[0; 16]), Offer::Short);
        let mut bucket = vec![0u8; BUCKET_MIN];
        bucket[0] = ASSET_TYPE_LINK as u8;
        assert_eq!(plan_offer(&bucket), Offer::Link);
        bucket[0] = ASSET_TYPE_LINK_FOLDER as u8;
        assert_eq!(plan_offer(&bucket), Offer::Link);
        bucket[0] = ASSET_TYPE_FOLDER as u8;
        // The all-zero bucket's folder id is zero, which 181-185 refuses
        // before any service read.
        assert_eq!(plan_offer(&bucket), Offer::ZeroFolder);
        bucket[1..].copy_from_slice(Uuid::from_u128(0x20).as_bytes());
        assert_eq!(
            plan_offer(&bucket),
            Offer::Folder(FolderOffer {
                folder_id: Uuid::from_u128(0x20),
                ids: [Uuid::from_u128(0x20)].into_iter().collect(),
            })
        );
    }

    /// The folder bucket's extra id chunks (190-195): the `Length >= 34 &&
    /// Length % 17 == 0` gate admits them, the loop reads the id at `i + 1`
    /// of each chunk from 17 to `Length - 17` inclusive, and the folder id
    /// itself is in the set (187-188). A bucket the gate refuses — shorter
    /// than two chunks, or not a whole number of them — contributes none.
    #[test]
    fn the_folder_bucket_reads_its_extra_id_chunks() {
        let folder = Uuid::from_u128(0x20);
        let first = Uuid::from_u128(0x40);
        let second = Uuid::from_u128(0x42);
        // 34 bytes: the folder and one chunk. The chunk's type byte (6) is
        // the dictionary's value, which the pin never reads, and lands here
        // nowhere.
        let mut bucket = vec![0u8; 34];
        bucket[0] = ASSET_TYPE_FOLDER as u8;
        bucket[1..17].copy_from_slice(folder.as_bytes());
        bucket[17] = 6;
        bucket[18..34].copy_from_slice(first.as_bytes());
        assert_eq!(
            plan_offer(&bucket),
            Offer::Folder(FolderOffer {
                folder_id: folder,
                ids: [folder, first].into_iter().collect(),
            })
        );
        // 51 bytes: two chunks, read in order.
        let mut bucket = vec![0u8; 51];
        bucket[0] = ASSET_TYPE_FOLDER as u8;
        bucket[1..17].copy_from_slice(folder.as_bytes());
        bucket[18..34].copy_from_slice(first.as_bytes());
        bucket[35..51].copy_from_slice(second.as_bytes());
        assert_eq!(
            plan_offer(&bucket),
            Offer::Folder(FolderOffer {
                folder_id: folder,
                ids: [folder, first, second].into_iter().collect(),
            })
        );
        // 20 bytes: the gate refuses (34 is the floor), so the three trailing
        // bytes contribute nothing even though a chunk would start at 17.
        let mut bucket = vec![0u8; 20];
        bucket[0] = ASSET_TYPE_FOLDER as u8;
        bucket[1..17].copy_from_slice(folder.as_bytes());
        bucket[17] = 6;
        bucket[18..20].copy_from_slice(&first.as_bytes()[..2]);
        assert_eq!(
            plan_offer(&bucket),
            Offer::Folder(FolderOffer {
                folder_id: folder,
                ids: [folder].into_iter().collect(),
            })
        );
        // 17 bytes: the folder alone.
        let mut bucket = vec![0u8; BUCKET_MIN];
        bucket[0] = ASSET_TYPE_FOLDER as u8;
        bucket[1..].copy_from_slice(folder.as_bytes());
        assert_eq!(
            plan_offer(&bucket),
            Offer::Folder(FolderOffer {
                folder_id: folder,
                ids: [folder].into_iter().collect(),
            })
        );
    }

    #[test]
    fn the_item_id_is_the_sixteen_bytes_at_offset_one() {
        let id = Uuid::from_u128(0x40);
        let mut bucket = vec![0u8; BUCKET_MIN];
        bucket[0] = 6;
        bucket[1..].copy_from_slice(id.as_bytes());
        assert_eq!(plan_offer(&bucket), Offer::Item(id));
        bucket[1..].copy_from_slice(Uuid::nil().as_bytes());
        assert_eq!(plan_offer(&bucket), Offer::ZeroItem);
    }

    #[test]
    fn a_byte_above_one_twenty_seven_is_not_a_link() {
        let mut bucket = vec![0u8; BUCKET_MIN];
        bucket[0] = 200;
        // (AssetType)200 is -56, which matches none of the three the arm
        // names, so the item branch reads the id: a zero id is the refusal.
        assert_eq!(plan_offer(&bucket), Offer::ZeroItem);
        bucket[1..].copy_from_slice(Uuid::from_u128(7).as_bytes());
        assert_eq!(plan_offer(&bucket), Offer::Item(Uuid::from_u128(7)));
    }

    #[test]
    fn the_copy_carries_the_source_and_a_new_id() {
        let copy = copy_item(&source(), &input()).expect("a copyable item is given");
        assert_eq!(copy.id, Uuid::from_u128(0x100));
        assert_eq!(copy.owner, Uuid::from_u128(2));
        assert_eq!(copy.asset_id, source().asset_id);
        assert_eq!(copy.name, "Given Item");
        assert_eq!(copy.asset_type, 6);
        assert_eq!(copy.inv_type, 6);
        assert_eq!(copy.group_id, Uuid::nil());
        assert!(!copy.group_owned);
        assert_eq!(copy.sale_price, 0);
        assert_eq!(copy.sale_type, 0);
    }

    /// 1267's `ExperienceID = item.ExperienceID`, the one field of the
    /// initialiser the copy takes off the source rather than the recipient, and
    /// none of 1424-1427's four clears touches. The same copy holds the four
    /// zeroes, so the link is the only field of the source's own that survives.
    #[test]
    fn the_copy_carries_the_source_experience_link() {
        let mut item = source();
        item.experience_id = Uuid::from_u128(0xc9);
        let copy = copy_item(&item, &input()).expect("a copyable item is given");
        assert_eq!(copy.experience_id, Uuid::from_u128(0xc9));
        assert_eq!(copy.group_id, Uuid::nil());
        assert!(!copy.group_owned);
        assert_eq!(copy.sale_price, 0);
        assert_eq!(copy.sale_type, 0);
    }

    #[test]
    fn a_link_item_and_another_owner_are_refused() {
        let mut item = source();
        item.asset_type = ASSET_TYPE_LINK as i32;
        assert_eq!(copy_item(&item, &input()), Err(REFUSE_LINKS.to_owned()));
        let mut item = source();
        item.owner = Uuid::from_u128(3);
        assert_eq!(copy_item(&item, &input()), Err(REFUSE_OWNER.to_owned()));
    }

    /// 1226 compares the item's own `int` against the enum's with no cast of the
    /// item's value, so an asset type outside the enum's range is copied and not
    /// refused. The pin's `AssetType` runs from -2 to 59 — 28 entries in the
    /// fixture's `enums.assetType`, the two the comparison names among them — and
    /// the service's column is an int nothing validates on the way in.
    ///
    /// 280 and -232 are the two the narrowing to `i8` would have refused: both
    /// have 24 in their low byte, and -231 and 281 have 25.
    #[test]
    fn an_asset_type_outside_the_enum_is_copied_not_refused() {
        for (asset_type, low_byte) in [(280i32, 24i8), (-232, 24), (281, 25), (-231, 25)] {
            let mut item = source();
            item.asset_type = asset_type;
            let copy = copy_item(&item, &input())
                .unwrap_or_else(|error| panic!("{asset_type} was refused: {error}"));
            // The copy keeps the service's own value; the narrowing happens where
            // the pin casts, and not here.
            assert_eq!(
                copy.asset_type, asset_type,
                "the copy keeps what the service sent"
            );
            assert!(
                asset_type > i8::MAX as i32 || asset_type < i8::MIN as i32,
                "{asset_type} fits an i8, so it is not the case this test is about"
            );
            // The element's Type is `EventQueueGetHandlers.cs` 501's
            // `(sbyte)item.AssetType`, so the viewer is told the low byte.
            let element = bulk_update_element(Uuid::from_u128(2), Uuid::from_u128(0x200), &copy);
            assert!(
                element.contains(&format!("<key>Type</key><integer>{low_byte}</integer>")),
                "{asset_type}: the element's Type is not the pin's cast of it: {element}"
            );
        }
        // 24 and 25 themselves are still refused, at both widths.
        for asset_type in [
            i32::from(ASSET_TYPE_LINK),
            i32::from(ASSET_TYPE_LINK_FOLDER),
        ] {
            let mut item = source();
            item.asset_type = asset_type;
            assert_eq!(copy_item(&item, &input()), Err(REFUSE_LINKS.to_owned()));
        }
    }

    #[test]
    fn the_transfer_permission_is_refused_and_bypass_admits() {
        let mut item = source();
        item.current_permissions = PERM_MOVE | PERM_MODIFY;
        assert_eq!(copy_item(&item, &input()), Err(REFUSE_TRANSFER.to_owned()));
        let mut input = input();
        input.bypass = true;
        assert!(copy_item(&item, &input).is_ok());
    }

    /// The rules [`text_field`] implements, written in literals of its own.
    ///
    /// The pinned encoder's bytes for the same eleven inputs are in
    /// `the_recorded_text_cuts_are_the_pinned_encoders`, which compares against
    /// the oracle's `text` block; this is the unit-level statement of the rules
    /// and reads nothing from the constants it exercises, so a wrong
    /// destination fails here as well as there.
    #[test]
    fn the_text_field_cuts_at_the_destination_and_terminates() {
        // The cuts below raise `im.viewer-name-bytes` twice and
        // `im.viewer-message-bytes` once. The lock keeps those raises out of
        // `the_three_text_bounds_report_their_cuts`'s counting window, which
        // reads the same two counters.
        let _limits = crate::parcels::limits_lock();
        // 255 and 1024 are the destinations `LLClientView.cs` 1206 and 1211
        // pass, written as literals so the assertion does not read the constant
        // it is checking.
        assert!(text_field("", NAME_MAX, IM_VIEWER_NAME_BYTES).is_empty());
        assert_eq!(text_field("abc", NAME_MAX, IM_VIEWER_NAME_BYTES), b"abc\0");
        let long = "a".repeat(300);
        let field = text_field(&long, NAME_MAX, IM_VIEWER_NAME_BYTES);
        assert_eq!(field.len(), 255);
        assert_eq!(field[254], 0);
        // A character that does not fit ends the cut, so a two-byte character
        // leaves the field one byte short of the maximum before the NUL.
        let wide = "é".repeat(200);
        let field = text_field(&wide, NAME_MAX, IM_VIEWER_NAME_BYTES);
        assert_eq!(field.len(), 255);
        assert_eq!(&field[..254], "é".repeat(127).as_bytes());
        assert_eq!(field[254], 0);
        // The message's destination, where 300 bytes are not a cut at all.
        assert_eq!(
            text_field(&long, MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES).len(),
            301
        );
        let over = "a".repeat(1025);
        let field = text_field(&over, MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES);
        assert_eq!(field.len(), 1024);
        assert_eq!(field[1023], 0);
        // A NUL inside the text is a byte, not the end of it, and a field whose
        // last byte is already one takes no second.
        assert_eq!(
            text_field("ab\0cd", NAME_MAX, IM_VIEWER_NAME_BYTES),
            b"ab\0cd\0"
        );
        assert_eq!(text_field("ab\0", NAME_MAX, IM_VIEWER_NAME_BYTES), b"ab\0");
        assert_eq!(text_field("\0", NAME_MAX, IM_VIEWER_NAME_BYTES), b"\0");
    }

    #[test]
    fn the_five_overwrite_options_are_the_ones_cleared() {
        // 0x1f0000 is the sum of the five the pin clears at 1376, and not the
        // six-bit span around them: bit 21 is ObjectHasMultipleItems, which
        // survives. `fixtures/give/cases.json`, `masks-flag-keep`, sets that
        // flag beside ObjectOverwriteBase and records the copy's flags.
        assert_eq!(OVERWRITE_FLAGS, 0x001f_0000);
        let mut item = source();
        item.flags = 0x0020_0000 | 0x0001_0000 | 0x0010_0000;
        let copy = copy_item(&item, &input()).expect("a copyable item is given");
        assert_eq!(copy.flags, 0x0020_0100);
        // 1372: the bit is named beside the literal, so a change to
        // `ITEM_FLAG_SLAM_PERM` fails here and not only in the element.
        assert_ne!(copy.flags & crate::take::ITEM_FLAG_SLAM_PERM, 0);
    }

    /// `creator_uuid` takes `UUID.TryParse`'s acceptance and nothing wider,
    /// measured against the pinned `OpenMetaverse.Types` over 22 candidate
    /// texts rather than read off the diff: the hyphenated and the 32-digit
    /// form in either case, with spaces trimmed from either end, and braces, a
    /// `urn:uuid:` prefix, a tab, a 33-character tail, a 35-character run and
    /// a non-hex digit all `UUID.Zero`. The last three assertions are what make
    /// the first block non-vacuous — `Uuid::parse_str` gives a real id for the
    /// braced and `urn:uuid:`-wrapped hyphenated form and refuses the same two
    /// wrapped in the compact form, so the expression this replaced fails here
    /// on exactly those two and not on all four.
    #[test]
    fn creator_uuid_takes_try_parse_and_nothing_wider() {
        let dashed = "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef";
        let compact = "3c59f7fe9dc847f98aafa9dd1fbc3bef";
        let expected = Uuid::parse_str(dashed).expect("the dashed form is a uuid");
        for accepted in [
            dashed.to_owned(),
            compact.to_owned(),
            dashed.to_uppercase(),
            format!(" {dashed} "),
            format!("  {dashed}"),
            format!("{compact} "),
            format!(" {compact}"),
        ] {
            assert_eq!(creator_uuid(&accepted), expected, "accepted: {accepted}");
        }
        for refused in [
            format!("{{{dashed}}}"),
            format!("urn:uuid:{dashed}"),
            format!("{{{compact}}}"),
            format!("urn:uuid:{compact}"),
            format!("\t{dashed}"),
            format!("{dashed}\t"),
            format!("{compact}1"),
            dashed[..35].to_owned(),
            String::new(),
        ] {
            assert_eq!(creator_uuid(&refused), Uuid::nil(), "refused: {refused}");
        }
        // The divergence, measured on both sides: `parse_str` takes the braced
        // and `urn:uuid:`-wrapped **hyphenated** form, which is where the two
        // implementations part. It refuses the same two wrapped in the compact
        // form, as `ParseGroupCount`, so on those four the old expression and
        // the pin meet and only the first two are a divergence.
        assert_eq!(
            Uuid::parse_str(&format!("{{{dashed}}}")).ok(),
            Some(expected)
        );
        assert_eq!(
            Uuid::parse_str(&format!("urn:uuid:{dashed}")).ok(),
            Some(expected)
        );
        assert_eq!(Uuid::parse_str(&format!("{{{compact}}}")).ok(), None);
        assert_eq!(Uuid::parse_str(&format!("urn:uuid:{compact}")).ok(), None);
    }

    /// The same acceptance seen end to end, through `bulk_update_element` and
    /// not through the helper alone: a copy whose creator id text the pin
    /// refuses writes `CreatorID` as the empty `<uuid />` and a CRC over the
    /// zero creator, and the same copy with the hyphenated text writes the id
    /// in full and a different CRC, the creator being one of the ids
    /// `inventory_crc` folds into its sum.
    #[test]
    fn the_element_writes_the_creator_id_the_pin_would_parse() {
        let dashed = "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef";
        fn crc_field(element: &str) -> &str {
            let head = "<key>CRC</key><binary>";
            let start = element.find(head).expect("the element carries a CRC");
            element[start + head.len()..]
                .split('<')
                .next()
                .expect("the CRC has bytes")
        }
        let build = |creator_id: &str| {
            let mut copy = copy_item(&source(), &input()).expect("a copyable item is given");
            copy.creator_id = creator_id.to_owned();
            (
                bulk_update_element(Uuid::from_u128(7), Uuid::from_u128(8), &copy),
                copy,
            )
        };
        let (refused, refused_copy) = build(&format!("{{{dashed}}}"));
        assert!(
            refused.contains("<key>CreatorID</key><uuid />"),
            "a braced creator id is UUID.Zero to the pin, and the element says so: {refused}"
        );
        let (taken, taken_copy) = build(dashed);
        assert!(
            taken.contains(&format!("<key>CreatorID</key><uuid>{dashed}</uuid>")),
            "the hyphenated form is written in full: {taken}"
        );
        assert_eq!(
            refused_copy.id, taken_copy.id,
            "only the creator id text differs"
        );
        assert_eq!(refused_copy.asset_id, taken_copy.asset_id);
        assert_ne!(refused_copy.creator_id, taken_copy.creator_id);
        assert_ne!(
            crc_field(&refused),
            crc_field(&taken),
            "the CRC folds the creator id, so the two elements differ"
        );
    }

    /// Q625: the three text bounds this row added report, read back out of
    /// `ferroan_limit_hits_total`. The cuts themselves are pinned by recorded
    /// bytes — `the_recorded_text_cuts_are_the_pinned_encoders` for the two
    /// `text_field` destinations, and the fixture's `given-long-name`,
    /// `given-wide-name` and `given-mixed-name` elements for `element_text` —
    /// so deleting a `hit` call, or passing another id as its `limit`, would
    /// leave every one of those green while the bound stops reporting. This is
    /// the shape `the_give_queue_binds_at_sixteen_and_reports_the_bound` uses
    /// for `region.give-jobs`: snapshot, cut, count the rise, and show a field
    /// inside its bound leaves the three counters alone. The two `im.viewer-*`
    /// ids are driven twice, once through `text_field` directly and once
    /// through `instant_message`, whose two call sites are where the id is
    /// chosen; `inventory.give-element-text` through `bulk_update_element`.
    ///
    /// The lock is what makes the equalities below this test's own.
    /// `ferroan_limit_hits_total` is process-global and cargo runs one binary's
    /// tests in parallel, so the three other tests in this crate that raise
    /// these ids hold the same lock: `the_text_field_cuts_at_the_destination_and_terminates`
    /// and `the_recorded_text_cuts_are_the_pinned_encoders`, which cut both
    /// `im.viewer-*` fields, and `every_recorded_offer_replays`, whose long,
    /// wide and mixed cases cut the element's text. Each assertion is an
    /// equality and not a `>`, for the reason the `region.info-text` one in
    /// `region_info.rs` gives: a second raiser arriving inside the window, or
    /// one cut reported twice, fails here loudly instead of letting someone
    /// else's count satisfy a lower bound.
    #[test]
    fn the_three_text_bounds_report_their_cuts() {
        let _limits = crate::parcels::limits_lock();
        let name = crate::parcels::limit_hits(IM_VIEWER_NAME_BYTES, "truncate");
        let message = crate::parcels::limit_hits(IM_VIEWER_MESSAGE_BYTES, "truncate");
        let element = crate::parcels::limit_hits(INVENTORY_GIVE_ELEMENT_TEXT, "truncate");

        // One cut at each bound and one hit each: 300 bytes into the 255-byte
        // name, 1,025 into the 1,024-byte message, and a 300-byte element name
        // over an empty description, so the element raises once and not twice.
        assert_eq!(
            text_field(&"a".repeat(300), NAME_MAX, IM_VIEWER_NAME_BYTES).len(),
            255
        );
        assert_eq!(
            text_field(&"a".repeat(1025), MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES).len(),
            1024
        );
        let mut copy = copy_item(&source(), &input()).expect("a copyable item is given");
        copy.name = "n".repeat(300);
        copy.description = String::new();
        let cut = bulk_update_element(Uuid::from_u128(2), Uuid::from_u128(0x200), &copy);
        assert!(
            cut.contains(&format!(
                "<key>Name</key><string>{}</string>",
                "n".repeat(255)
            )),
            "the element carries the 255 bytes `new osUTF8(item.Name, 255)` leaves"
        );
        assert_eq!(
            crate::parcels::limit_hits(IM_VIEWER_NAME_BYTES, "truncate"),
            name + 1,
            "the name cut reports im.viewer-name-bytes once and once only"
        );
        assert_eq!(
            crate::parcels::limit_hits(IM_VIEWER_MESSAGE_BYTES, "truncate"),
            message + 1,
            "the message cut reports im.viewer-message-bytes once and once only"
        );
        assert_eq!(
            crate::parcels::limit_hits(INVENTORY_GIVE_ELEMENT_TEXT, "truncate"),
            element + 1,
            "the element cut reports inventory.give-element-text once and once only"
        );

        // The same two fields through the packet's own call sites, which are
        // where the two ids are chosen: a wrong `limit` argument at 756 or 757
        // moves a count onto another id and fails here, where the direct calls
        // above cannot see it.
        let mut job = GiveJob {
            offer: InventoryOffer {
                sender: Uuid::from_u128(1),
                recipient: Uuid::from_u128(2),
                from_name: "a".repeat(300),
                message: "a".repeat(1025),
                position: [0.0, 0.0, 0.0],
                from_group: false,
            },
            asset_type: 6,
            target: GiveTarget::Item(input().id),
            timestamp: 1_700_000_456,
        };
        let sent = instant_message(&job, copy.id, Uuid::nil(), DEFAULT_PARENT_ESTATE_ID);
        assert_eq!(sent.message_block.from_agent_name.len(), 255);
        assert_eq!(sent.message_block.message.len(), 1024);
        assert_eq!(
            crate::parcels::limit_hits(IM_VIEWER_NAME_BYTES, "truncate"),
            name + 2,
            "the packet's name cut reports im.viewer-name-bytes through 756"
        );
        assert_eq!(
            crate::parcels::limit_hits(IM_VIEWER_MESSAGE_BYTES, "truncate"),
            message + 2,
            "the packet's message cut reports im.viewer-message-bytes through 757"
        );
        assert_eq!(
            crate::parcels::limit_hits(INVENTORY_GIVE_ELEMENT_TEXT, "truncate"),
            element + 1,
            "the packet carries no element text, so the element count stands"
        );

        // The same three fields at their bounds and not past them: 254 bytes
        // plus the terminator, 1,023 plus the terminator, a 255-byte element
        // name, which is the bound `element_text` returns early on, and a packet
        // whose two texts fit. Nothing cuts, so nothing reports and the three
        // counters stand where the cuts above left them.
        assert_eq!(
            text_field(&"a".repeat(254), NAME_MAX, IM_VIEWER_NAME_BYTES).len(),
            255
        );
        assert_eq!(
            text_field(&"a".repeat(1023), MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES).len(),
            1024
        );
        copy.name = "n".repeat(255);
        let whole = bulk_update_element(Uuid::from_u128(2), Uuid::from_u128(0x200), &copy);
        assert!(
            whole.contains(&format!(
                "<key>Name</key><string>{}</string>",
                "n".repeat(255)
            )),
            "the element carries all 255 bytes when the name fits"
        );
        job.offer.from_name = "Giver Resident".to_owned();
        job.offer.message = "here you go".to_owned();
        let whole_message = instant_message(&job, copy.id, Uuid::nil(), DEFAULT_PARENT_ESTATE_ID);
        assert_eq!(
            whole_message.message_block.from_agent_name,
            b"Giver Resident\0"
        );
        assert_eq!(whole_message.message_block.message, b"here you go\0");
        assert_eq!(
            crate::parcels::limit_hits(IM_VIEWER_NAME_BYTES, "truncate"),
            name + 2,
            "a name inside its bound reports nothing"
        );
        assert_eq!(
            crate::parcels::limit_hits(IM_VIEWER_MESSAGE_BYTES, "truncate"),
            message + 2,
            "a message inside its bound reports nothing"
        );
        assert_eq!(
            crate::parcels::limit_hits(INVENTORY_GIVE_ELEMENT_TEXT, "truncate"),
            element + 1,
            "an element name at its bound reports nothing"
        );
    }
}
/// The replay of `fixtures/give/cases.json`, written by `tools/give-oracle`
/// against the pin's own `InventoryTransferModule`, `Scene.GiveInventoryItem`
/// and `EventQueueGetModule.SendBulkUpdateInventoryItem`.
///
/// Four values in the recording are not storable and are checked here rather
/// than compared: the copy's id, which the pin draws with `UUID.Random()`, the
/// transaction id the queue draws for it, the CRC over both, and the creation
/// stamp. Each is asserted against what Ferroan built and then replaced with
/// the recording's own token, so every other byte of the element compares
/// literally. The CRC's *formula* is pinned separately, against the fixture's
/// fixed-id block, and the copy's id is asserted to be the one the worker drew.
#[cfg(test)]
mod replay {
    use super::*;
    use base64::Engine;
    use ferroan_protocol::msgs::BulkUpdateInventory;
    use ferroan_protocol::{Msg, Writer};
    use serde::Deserialize;
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    use crate::iar::{FolderContents, IarFolderContents, PushFolder, PushItem, folder_packets};
    use crate::inventory_ops::{MoveItem, MoveJob, MoveSlot};

    const ID: &str = "«id»";
    const ID_HEX: &str = "«id-hex»";
    const TRANSACTION: &str = "«transaction»";
    const CRC: &str = "«crc»";
    const DATE: &str = "«date»";

    /// The oracle's fixed uuids, each with the pin's `00000000-0000-4000-8000-`
    /// prefix so the byte order the bucket reads is the one the recording used.
    const PREFIX: &str = "00000000-0000-4000-8000-";
    fn pinned(tail: &str) -> Uuid {
        Uuid::parse_str(&format!("{PREFIX}{tail}")).expect("the fixture's own uuid")
    }
    fn sender() -> Uuid {
        pinned("000000000001")
    }
    fn recipient() -> Uuid {
        pinned("000000000002")
    }
    fn creator() -> Uuid {
        pinned("000000000004")
    }
    fn source_item() -> Uuid {
        pinned("000000000040")
    }
    fn source_asset() -> Uuid {
        pinned("000000000041")
    }
    fn object_folder() -> Uuid {
        pinned("000000000010")
    }
    fn root_folder() -> Uuid {
        pinned("000000000012")
    }
    fn fixed_id() -> Uuid {
        pinned("000000000077")
    }
    /// Q626: the sender's folder and the two top items the multi-id bucket
    /// names, the rig's own fixed ids (`tools/give-oracle/Program.cs` 68-72).
    fn given_folder() -> Uuid {
        pinned("000000000080")
    }
    fn folder_item_a() -> Uuid {
        pinned("000000000082")
    }
    fn folder_item_b() -> Uuid {
        pinned("000000000083")
    }
    /// Q665: the other agent the rig owns (`tools/give-oracle/Program.cs` 54),
    /// the owner of the copy in the `CopyOwnedByOther` cases.
    fn other() -> Uuid {
        pinned("000000000003")
    }
    /// Q665: the copy the offer's give left behind, the Trash folder the
    /// decline moves it under, and the destination folder the task accept's
    /// bucket names (`tools/give-oracle/Program.cs` 309-311).
    fn copy() -> Uuid {
        pinned("0000000000a0")
    }
    fn trash_folder() -> Uuid {
        pinned("0000000000a1")
    }
    fn dest_folder() -> Uuid {
        pinned("0000000000a2")
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fixture {
        /// The pin's own `EstateSettings.m_ParentEstateID` field initialiser,
        /// read off a default `EstateSettings` by the oracle. Every case sets
        /// the field to the oracle's own `EstateId` before the run, so this is
        /// the only place the recording observes what a stock region carries.
        default_parent_estate_id: u32,
        enums: Enums,
        /// The two byte conversions the bucket reads and writes, over the
        /// fixture's fixed id: what `FixedId.ToBytes(bucket, 1)` wrote at offset
        /// 1, what `new UUID(bucket, 1)` read back out of those bytes, and the
        /// zero id's pair beside them. `the_recorded_uuid_block_is_the_pins_bucket_byte_order`
        /// is the only reader; until it existed nothing did, and the replay's own
        /// bucket comparison substitutes Rust's bytes into the pin's template.
        uuid: FixtureUuid,
        crc: FixtureCrc,
        text: TextCuts,
        field_to_string: FieldToStringCuts,
        cases: Vec<Case>,
        /// Q665 (P5.34): the accept and decline arms' recordings, one per
        /// response case — what the pinned module decided, moved, sent and
        /// walked for each shape of the acceptor's answer.
        responses: Vec<ResponseRecorded>,
        /// Q854 (P5.101): the viewer's own inventory moves, one per recorded
        /// packet shape — the service calls the pinned `Scene.MoveInventoryItem`
        /// made, the rows it read back and the `BulkUpdateInventory` elements
        /// its mover's viewer was sent.
        moves: Vec<MoveRecorded>,
        /// Q855 (P5.102): the viewer's own inventory removals, one per recorded
        /// packet shape — the `DeleteFolders` and `DeleteItems` calls the pinned
        /// `Scene.RemoveInventoryFolder` (`Scene.Inventory.cs` 1871-1875) and
        /// `Scene.RemoveInventoryItem` (1855-1863) made, and the ids each was
        /// asked for. Neither sends the viewer anything, so there are no
        /// elements here and nothing for the event queue to carry.
        removals: Vec<RemoveRecorded>,
        /// The events `Scene.SubscribeToClientInventoryEvents`
        /// (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3670-3690) binds
        /// on an `IClientAPI`, sorted by the oracle. `OnChangeInventoryItemFlags`
        /// is not among them, which is the whole of the parity claim for packet
        /// 271: the pin's handler
        /// (`LLClientView.cs` 11647-11655) returns when the event has no
        /// subscriber, and nothing in the pin subscribes it.
        inventory_subscriptions: Vec<String>,
    }

    /// The recording's `uuid` block, written by `tools/give-oracle/Program.cs`'s
    /// `UuidBytes()` (884-901) over the fixture's fixed id.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct FixtureUuid {
        /// The seventeen bytes the pin wrote: the asset type at 0 and
        /// `FixedId.ToBytes(bucket, 1)`'s sixteen at 1 (886-888).
        write: String,
        /// `bucket.Length` (895), seventeen.
        write_length: usize,
        /// The text `new UUID(bucket, 1)` read back out of them (889, 896).
        parse: String,
        /// The oracle's own `round == FixedId` (897).
        parse_round_trip: bool,
        /// `UUID.Zero.ToBytes(zero, 1)` over seventeen zeroes (890-891, 899).
        zero_write: String,
        /// `new UUID(zero, 1).ToString()` (900).
        zero_parse: String,
    }

    /// The two text fields the rewritten message carries, cut by the pin's own
    /// `Util.osUTF8Getbytes` at the parameters `LLClientView.cs` 1206 and 1211
    /// pass. [`text_field`] is the port and the recorded fields are what it has
    /// to reproduce, so the cut is pinned by the pinned encoder and not by a
    /// literal written beside the function.
    #[derive(Deserialize)]
    struct TextCuts {
        name: NameCuts,
        message: MessageCuts,
    }

    #[derive(Deserialize)]
    struct NameCuts {
        max: usize,
        fields: Vec<NameCut>,
    }

    /// One recorded name field. The bytes are recorded whole: at most 255 of
    /// them, and a mismatch here says which byte moved.
    #[derive(Deserialize)]
    struct NameCut {
        text: String,
        length: usize,
        hex: String,
    }

    #[derive(Deserialize)]
    struct MessageCuts {
        max: usize,
        fields: Vec<MessageCut>,
    }

    /// One recorded message field, as a digest beside its length. At most 1,024
    /// bytes and a run of one or two values in every recorded case, so the
    /// digest carries the bytes and the length carries the cut.
    #[derive(Deserialize)]
    struct MessageCut {
        text: String,
        length: usize,
        sha256: String,
    }

    /// What the pin's own `Util.FieldToString` returns for the byte arrays a
    /// viewer's `FromAgentName` field can carry. `ferroan_protocol`'s
    /// `field_to_string` is the port and the recorded outputs are what it has
    /// to reproduce, so the decode is pinned by the pinned decoder and not by
    /// a literal written beside the function.
    #[derive(Deserialize)]
    struct FieldToStringCuts {
        fields: Vec<FieldToStringCut>,
    }

    /// One recorded input and the string the pinned decoder returned for it.
    #[derive(Deserialize)]
    struct FieldToStringCut {
        text: String,
        output: String,
    }

    /// One enum's declaration, as `Enum.GetUnderlyingType` and the assembly that
    /// declares it record it. `AssetType` is in `OpenMetaverse.Types` and not in
    /// `OpenMetaverse`, so the assembly is part of the fact and not decoration.
    #[derive(Deserialize)]
    struct Underlying {
        r#type: String,
        assembly: String,
        version: Option<String>,
    }

    /// The enums the pin's own assembly declares, recorded beside the cases.
    /// `folderType` and `inventoryItemFlags` arrive as strings because the
    /// oracle wrote them through `Convert.ToString`; `dialog` is a number.
    /// `underlying` says what each is declared over, which the values alone
    /// cannot show: a negative member rules out an unsigned type but not `sbyte`
    /// against `short` against `int`.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Enums {
        dialog: BTreeMap<String, u8>,
        asset_type: BTreeMap<String, String>,
        folder_type: BTreeMap<String, String>,
        inventory_item_flags: BTreeMap<String, String>,
        underlying: BTreeMap<String, Underlying>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct FixtureCrc {
        value: u32,
        bytes: String,
        base64: String,
        /// `SendBulkUpdateInventoryItem`'s own sum over the same fixed ids.
        /// Its `FULL_MASK_PERMISSIONS` (`EventQueueGetHandlers.cs` 468) is
        /// seven hex F and the create-update one
        /// (`LLClientView.cs` 2869) is eight, so the two values differ and
        /// neither can stand in for the other.
        bulk: FixtureCrcBulk,
        /// Q941: `PermissionMask.All`'s sum over the same fixed ids — the third
        /// mask set the fixture pins. `Scene.ChangePlacement`'s 682 reaches the
        /// two-array overload of `SendBulkUpdateInventory`, whose 13685-13692
        /// passes it at all four permission arguments, and that element is
        /// recorded as `placementBodies` with its `CRC` stripped to `«crc»`, so
        /// this block and `placement_element` are the only two places the
        /// recording says what the mask is.
        placement: FixtureCrcBulk,
        /// What the pin's own `EventQueueGetModule.SendBulkUpdateInventoryItem`
        /// wrote into each element's `CRC`, counted while the cases ran. The
        /// element's CRC is the one field no recorded case carries, because it is
        /// computed over the copy id the run drew, so this block is the only
        /// observation of it: `elements` is how many the pin wrote, `matched` how
        /// many equalled `Helpers.InventoryCRC` over that item's own six ids at
        /// `mask`, and `mismatched` names the rest.
        element: FixtureCrcElement,
        /// Q941: the same observation over the three placement elements the pin's
        /// own writer enqueued for 682, recomputed at `PermissionMask.All` and
        /// not at `BulkFullMask`. `mask` is the pin's enum value as the compiler
        /// sees it, which is what pins
        /// [`PLACEMENT_CRC_MASK`](crate::placement::PLACEMENT_CRC_MASK) against
        /// `Util.cs` 86 rather than against this module's reading of it.
        placement_element: FixtureCrcElement,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct FixtureCrcElement {
        mask: String,
        elements: u32,
        matched: u32,
        mismatched: Vec<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct FixtureCrcBulk {
        value: u32,
        bytes: String,
        base64: String,
    }

    #[derive(Deserialize)]
    struct Case {
        input: Input,
        expected: Expected,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        name: String,
        present: bool,
        self_recipient: bool,
        propagate: bool,
        bypass: bool,
        bucket_type: u8,
        bucket_length: usize,
        zero_item_id: bool,
        item_type: i32,
        item_inv_type: i32,
        item_current: u32,
        item_base: u32,
        item_next: u32,
        item_everyone: u32,
        item_group: u32,
        item_flags: u32,
        owned_by_other: bool,
        missing_item: bool,
        no_folder_for_type: bool,
        no_root_folder: bool,
        add_item_fails: bool,
        item_name: String,
        item_description: String,
        sale_price: i32,
        sale_type: u8,
        // Q626 (P5.33) folder give. `give_folder` is what tells a folder case
        // from an item case; the rest shape the sender's folder tree and the
        // bucket, and the refusals.
        give_folder: bool,
        folder_type: i32,
        folder_name: String,
        folder_version: i32,
        missing_folder: bool,
        zero_folder_id: bool,
        single_id_bucket: bool,
        trailing_partial_bucket: bool,
        folder_child: bool,
        child_denied_type: bool,
        top_item_no_transfer: bool,
        no_recipient_root: bool,
        /// Q666: what the rig's transfer-module fake answers the off-region
        /// branch's callback with. Only the two absent-recipient cases that set
        /// it can record the giver's alert, so the replay reads it back rather
        /// than inferring it from the alert's absence.
        transfer_fails: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Expected {
        calls: Vec<String>,
        agent_alerts: Vec<String>,
        alerts: Vec<String>,
        added: Vec<Recorded>,
        deleted: Vec<String>,
        bulk_updates: Vec<Recorded>,
        recipient_messages: Vec<RecordedMessage>,
        transferred: Vec<RecordedMessage>,
        elements: Vec<String>,
        // Q626 folder give: the copies the scene stored and the walk's packets
        // over them. Empty and null for the item path.
        folders: Vec<RecordedFolder>,
        folder_items: Vec<RecordedFolderItem>,
        bulk_folder: Option<Vec<RecordedPacket>>,
    }

    /// Q665: one recorded accept or decline input beside what the pinned
    /// module produced for it — the fixture's `responses` section.
    #[derive(Deserialize)]
    struct ResponseRecorded {
        input: ResponseInput,
        expected: ResponseExpected,
    }

    /// One response input, as `tools/give-oracle/Program.cs`'s `ResponseCase`
    /// records it: the dialog, the copy's state, and the inventory behind it.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ResponseInput {
        name: String,
        dialog: u8,
        giver_present: bool,
        copy_is_folder: bool,
        missing_copy: bool,
        already_in_place: bool,
        missing_trash: bool,
        zero_session: bool,
        missing_destination: bool,
        zero_destination: bool,
        short_bucket: bool,
        copy_owned_by_other: bool,
    }

    /// What the pinned module produced: its own call order, the alerts, the
    /// moves, the item the item branch handed the viewer, the folder walk's
    /// transaction and packets, and the forward as the giver received it —
    /// `forwarded` when the giver is a presence, `transferred` when the
    /// module's off-region branch carried it.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ResponseExpected {
        calls: Vec<String>,
        agent_alerts: Vec<String>,
        moved: Vec<String>,
        create_updates: Vec<RecordedFolderItem>,
        callback_ids: Vec<u32>,
        bulk_transaction: Option<String>,
        bulk_folder: Option<Vec<RecordedPacket>>,
        forwarded: Vec<RecordedMessage>,
        transferred: Vec<RecordedMessage>,
    }

    /// `DescribeFolder` of the C# oracle: one folder copy the scene stored.
    #[derive(Debug, Deserialize)]
    struct RecordedFolder {
        id: Uuid,
        parent: Uuid,
        #[serde(rename = "type")]
        type_code: i32,
        name: String,
        version: i32,
    }

    /// `DescribeFolderItem` of the C# oracle: one item copy under the names
    /// `GenerateBulkUpdateItemDataBlock` carries it, so the replay rebuilds the
    /// walk's tree from this rather than a read-back of the packet.
    #[derive(Debug, Deserialize)]
    struct RecordedFolderItem {
        item_id: Uuid,
        asset_id: Uuid,
        creator_id: Uuid,
        folder: Uuid,
        owner: Uuid,
        group_id: Uuid,
        group_owned: bool,
        name: String,
        description: String,
        inv_type: i32,
        asset_type: i32,
        sale_type: i32,
        sale_price: i32,
        base_mask: u32,
        owner_mask: u32,
        everyone_mask: u32,
        next_mask: u32,
        group_mask: u32,
        flags: u32,
        creation_date: i32,
    }

    /// Q854 (P5.101): one recorded inventory move — the blocks the packet
    /// carried and the shape the rig's store held, then what the pinned
    /// `Scene.MoveInventoryItem` (`Scene.Inventory.cs` 1685-1700) did with them.
    #[derive(Debug, Deserialize)]
    struct MoveRecorded {
        input: MoveInput,
        expected: MoveExpected,
    }

    /// One recorded move's packet: `LLClientView.HandleMoveInventoryItem`
    /// (`LLClientView.cs` 10525-10545) builds one `InventoryItemBase` per
    /// `InventoryData` block, and the oracle records the decoded fields rather
    /// than a wire packet, because the decode is Ferroan circuit's and is proved
    /// by `an_inventory_move_packet_posts_the_scene_call`.
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct MoveInput {
        name: String,
        items: Vec<MoveBlock>,
        /// The ids the rig's store holds nothing for: the pin's `GetItem`
        /// answers null and the block sends nothing (1696-1698).
        missing: Vec<Uuid>,
        /// What the rig's fake `MoveItems` answers, inverted: the pin discards
        /// it but warns (1691-1692), and the read-backs run whatever it said.
        move_refused: bool,
    }

    /// One `InventoryData` block: `ItemID`, `FolderID` and
    /// `Util.FieldToString(NewName)` (`Util.cs` 1680-1740).
    #[derive(Debug, Deserialize)]
    struct MoveBlock {
        id: Uuid,
        folder: Uuid,
        name: String,
    }

    /// What the pinned scene did: the calls in order, the `MoveItems` lines, the
    /// rows it read back and the elements its mover's viewer was sent.
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct MoveExpected {
        calls: Vec<String>,
        moved: Vec<String>,
        bulk_updates: Vec<RecordedFolderItem>,
        elements: Vec<String>,
    }

    /// Q855 (P5.102): one recorded removal — the ids the packet carried and
    /// which of the two scene methods the packet's handlers raise, then what the
    /// pinned scene did with them.
    #[derive(Debug, Deserialize)]
    struct RemoveRecorded {
        input: RemoveInput,
        expected: RemoveExpected,
    }

    /// One recorded removal's packet. `HandleRemoveInventoryItem`
    /// (`LLClientView.cs` 10547-10559), `HandleRemoveInventoryFolder`
    /// (10561-10573) and `HandleRemoveInventoryObjects` (10575-10590) each build
    /// one `List<UUID>` and raise one or both events, and the oracle records the
    /// decoded ids rather than a wire packet, because the decode is Ferroan
    /// circuit's and is proved by
    /// `the_three_removal_packets_post_the_circuits_agent_and_the_packet_ids`.
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RemoveInput {
        name: String,
        /// The `FolderData.FolderID` ids, in packet order and nil among them.
        folders: Vec<Uuid>,
        /// The `ItemData.ItemID` ids, in packet order.
        items: Vec<Uuid>,
        /// Whether the packet raises `OnRemoveInventoryFolder`: 270 does not,
        /// 276 and 284 do.
        raise_folder: bool,
        /// Whether the packet raises `OnRemoveInventoryItem`: 276 does not, 270
        /// and 284 do, and 284 raises the folder one first.
        raise_item: bool,
    }

    /// What the pinned scene did: the calls in order and one line per id each
    /// delete was asked for, naming the call, the principal and the id.
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RemoveExpected {
        calls: Vec<String>,
        removed: Vec<String>,
    }

    /// One recorded walk packet: the agent, the one transaction the pin drew
    /// for the walk, and the bytes `BulkUpdateInventoryPacket.ToBytes` wrote.
    #[derive(Debug, Deserialize)]
    struct RecordedPacket {
        agent: Uuid,
        transaction: Uuid,
        b64: String,
    }

    /// `DescribeItem` of the C# oracle: one stored or bulk-updated item.
    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Recorded {
        id_generated: bool,
        asset_id: String,
        folder: String,
        owner: String,
        name: String,
        description: String,
        asset_type: i32,
        inv_type: i32,
        creator_id: String,
        creator_data: String,
        current_permissions: u32,
        base_permissions: u32,
        next_permissions: u32,
        every_one_permissions: u32,
        group_permissions: u32,
        flags: u32,
        group_id: String,
        group_owned: bool,
        sale_type: u8,
        sale_price: i32,
        creation_date_is_now: bool,
        creation_date_from_source: bool,
        experience_id: String,
    }

    /// `DescribeMessage` of the C# oracle: one instant message the module sent
    /// or handed to the transfer module.
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RecordedMessage {
        from_agent_id: String,
        from_agent_name: String,
        to_agent_id: String,
        dialog: u8,
        from_group: bool,
        message: String,
        session_id: String,
        offline: u8,
        position: [f32; 3],
        binary_bucket: String,
        bucket_length: usize,
        parent_estate_id: u32,
        region_id: String,
        timestamp_set: bool,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
            .expect("the give fixture parses")
    }

    /// `DEFAULT_PARENT_ESTATE_ID` is the pin's own field initialiser and not a
    /// number chosen beside the frame, so the recording has to carry it: the
    /// oracle sets `ParentEstateID` to its own `EstateId` in every case, and the
    /// wire test that reads the packet compares this value rather than the
    /// constant. Changing the constant to 0 or 2 fails here.
    #[test]
    fn the_default_parent_estate_id_is_the_pins_own_initialiser() {
        let recorded = fixture().default_parent_estate_id;
        assert_eq!(recorded, 1, "the pin declares `m_ParentEstateID = 1`");
        assert_eq!(
            DEFAULT_PARENT_ESTATE_ID, recorded,
            "the frame installs the recording's number and nothing on the region side assigns it"
        );
    }

    /// The recording's `uuid` block, read against the two conversions the
    /// packet's bucket makes.
    ///
    /// `tools/give-oracle/README.md` 22 names this block as what pins them, and
    /// until this test read it nothing did. The replay's own bucket comparison is
    /// self-consistent by construction: it substitutes `copy.id.as_bytes()` into
    /// the pin's template at `ID_HEX` and compares the result, so a Rust byte
    /// order that differed from the pin's would pass every test while misreading
    /// a live viewer's item id. The block is the one place the recording observes
    /// the pin's own `FixedId.ToBytes(bucket, 1)` and `new UUID(bucket, 1)` over
    /// a known id, and what it says is checked here in both directions and then
    /// driven through both halves of the production path: `plan_offer` with the
    /// pin's own recorded bytes, and `instant_message` with a copy whose id is
    /// the recording's fixed id, so the bucket Ferroan writes is compared with
    /// the bucket the pin wrote rather than with itself.
    #[test]
    fn the_recorded_uuid_block_is_the_pins_bucket_byte_order() {
        let fixture = fixture();
        let recorded = &fixture.uuid;
        let written = unhex(&recorded.write);
        assert_eq!(
            written.len(),
            recorded.write_length,
            "the block's own length, which 895 records"
        );
        assert_eq!(written.len(), BUCKET_MIN, "163-164's seventeen bytes");
        // 887: the asset type byte the oracle wrote, named by the recording's own
        // `enums` block rather than by a literal beside this test.
        assert_eq!(
            i32::from(written[0]),
            fixture.enums.asset_type["Object"]
                .parse::<i32>()
                .expect("the recorded enum"),
            "the bucket's type byte is the pin's `AssetType.Object`"
        );
        let id = Uuid::parse_str(&recorded.parse).expect("the recording's own text");
        assert_eq!(id, fixed_id(), "the block is over the fixture's fixed id");
        // 164-165: `new UUID(im.binaryBucket, 1)` reads the sixteen bytes at
        // offset 1 "in the hyphenated text's own order", which is the order
        // `Uuid::as_bytes` gives. The pin's write and the pin's read are the same
        // bytes, so a port that rearranges them fails here and not only in a
        // round trip with itself.
        assert_eq!(
            id.as_bytes(),
            &written[1..BUCKET_MIN],
            "the bytes the pin wrote are the canonical order Rust reads"
        );
        assert_eq!(
            Uuid::from_bytes(written[1..BUCKET_MIN].try_into().expect("sixteen bytes")).to_string(),
            recorded.parse,
            "and the bytes Rust would write are the text the pin read back"
        );
        // 890-891 and 899-900: the zero id's pair, which the `zero-item-id` case
        // drives at 219-223. The oracle zeroes seventeen bytes and writes the
        // zero id at offset 1, so byte 0 is not an asset type here.
        let zero = unhex(&recorded.zero_write);
        assert_eq!(zero.len(), BUCKET_MIN, "the oracle zeroes the whole bucket");
        assert_eq!(
            &zero[1..],
            Uuid::nil().as_bytes(),
            "the zero id's own bytes"
        );
        assert_eq!(
            Uuid::parse_str(&recorded.zero_parse).expect("the zero text"),
            Uuid::nil(),
            "and `new UUID(zero, 1)` reads `UUID.Zero` back out of them"
        );
        assert!(
            recorded.parse_round_trip,
            "the oracle's own `round == FixedId` at 897, which the two \
             conversions above reproduce independently"
        );
        // The production path, driven with the pin's recorded bytes and compared
        // with the pin's recorded text: 163-223's decision over this bucket, and
        // the zero branch's over the same bucket with the id cleared.
        assert_eq!(plan_offer(&written), Offer::Item(id));
        let mut cleared = written.clone();
        cleared[1..].fill(0);
        assert_eq!(plan_offer(&cleared), Offer::ZeroItem);

        // The write direction, through the packet's own builder: a copy whose id
        // is the recording's fixed id and a job whose asset type is the byte the
        // oracle wrote produce the recorded bucket byte for byte. This is the
        // half `every_recorded_offer_replays` cannot see, because it substitutes
        // `copy.id.as_bytes()` into the pin's template at `ID_HEX` and compares
        // that with what `instant_message` wrote, so Rust's bytes sit on both
        // sides of the comparison. 252 is `copyID.ToBytes(im.binaryBucket, 1)`.
        let source = GiveSource {
            asset_id: source_asset(),
            name: "Given Item".to_owned(),
            description: String::new(),
            asset_type: 6,
            inv_type: 6,
            current_permissions: 0x0009_e000,
            next_permissions: PERM_MOVE | PERM_TRANSFER,
            everyone_permissions: 0,
            base_permissions: 0x0009_e000,
            group_permissions: 0,
            flags: 0,
            creator_id: creator().to_string(),
            creator_data: String::new(),
            owner: sender(),
            experience_id: Uuid::nil(),
        };
        let draw = CopyInput {
            recipient: recipient(),
            sender: sender(),
            folder: Uuid::nil(),
            propagate: true,
            bypass: false,
            id: fixed_id(),
            creation_date: 1_700_000_123,
        };
        let copy = copy_item(&source, &draw).expect("a copyable item is given");
        assert_eq!(
            copy.id,
            fixed_id(),
            "the copy carries the id the frame supplied"
        );
        let job = GiveJob {
            offer: InventoryOffer {
                sender: sender(),
                recipient: recipient(),
                from_name: "Giver Resident".to_owned(),
                message: String::new(),
                position: [0.0, 0.0, 0.0],
                from_group: false,
            },
            // The byte 1665-1671 already checked against the recording's own
            // `enums` block, so no conversion is left to do: it is a `u8` and the
            // job takes a `u8`.
            asset_type: written[0],
            target: GiveTarget::Item(source_item()),
            timestamp: 1_700_000_456,
        };
        let sent = instant_message(&job, copy.id, Uuid::nil(), DEFAULT_PARENT_ESTATE_ID);
        assert_eq!(
            sent.message_block.binary_bucket, written,
            "250-252: the seventeen bytes the pin wrote, and the order they are in"
        );
    }

    /// The recording's hex, decoded. [`upper_hex`] is the encode beside it and is
    /// what the element and bucket comparisons use.
    fn unhex(text: &str) -> Vec<u8> {
        text.as_bytes()
            .chunks(2)
            .map(|pair| {
                let ascii = std::str::from_utf8(pair).expect("the recording's hex is ascii");
                u8::from_str_radix(ascii, 16).expect("the recording's hex is valid")
            })
            .collect()
    }

    /// The packet's binary bucket, as the oracle builds it.
    fn bucket(input: &Input) -> Vec<u8> {
        if input.give_folder {
            return folder_bucket(input);
        }
        let mut bucket = vec![0u8; input.bucket_length];
        if bucket.is_empty() {
            return bucket;
        }
        bucket[0] = input.bucket_type;
        if bucket.len() < BUCKET_MIN {
            return bucket;
        }
        let id = if input.zero_item_id {
            Uuid::nil()
        } else {
            source_item()
        };
        bucket[1..BUCKET_MIN].copy_from_slice(id.as_bytes());
        bucket
    }

    /// Q626: the folder bucket the rig built (`tools/give-oracle/Program.cs`'s
    /// `FolderBucket`), reproduced byte for byte so `plan_offer` reads the same
    /// ids the pin did. The asset type is `Folder`, the folder id at offset 1,
    /// and — unless the case narrows it — one 17-byte chunk per top item the
    /// 190-195 loop reads into the id set. A single-id bucket is seventeen
    /// bytes; a twenty-byte bucket carries a trailing partial chunk the gate
    /// (`Length >= 34 && Length % 17 == 0`) refuses.
    fn folder_bucket(input: &Input) -> Vec<u8> {
        let mut head = vec![0u8; BUCKET_MIN];
        head[0] = 8; // AssetType.Folder
        let folder = if input.zero_folder_id {
            Uuid::nil()
        } else {
            given_folder()
        };
        head[1..BUCKET_MIN].copy_from_slice(folder.as_bytes());
        if input.zero_folder_id || input.single_id_bucket {
            return head;
        }
        if input.trailing_partial_bucket {
            let mut bucket = vec![0u8; 20];
            bucket[..BUCKET_MIN].copy_from_slice(&head);
            bucket[BUCKET_MIN] = 6; // AssetType.Object
            bucket[BUCKET_MIN + 1..].copy_from_slice(&folder_item_a().as_bytes()[..2]);
            return bucket;
        }
        let mut bucket = vec![0u8; 3 * BUCKET_MIN];
        bucket[..BUCKET_MIN].copy_from_slice(&head);
        bucket[BUCKET_MIN] = 6;
        bucket[BUCKET_MIN + 1..2 * BUCKET_MIN].copy_from_slice(folder_item_a().as_bytes());
        bucket[2 * BUCKET_MIN] = 6;
        bucket[2 * BUCKET_MIN + 1..].copy_from_slice(folder_item_b().as_bytes());
        bucket
    }

    fn upper_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    /// Replace the value one named element carries, and assert Ferroan built
    /// that value. A number that also appears elsewhere in the element cannot
    /// be canonicalised by mistake this way.
    fn tokenise(element: &mut String, key: &str, value: &str, token: &str) {
        let needle = format!("<key>{key}</key>");
        let at = element
            .find(&needle)
            .unwrap_or_else(|| panic!("the element has no {key}"));
        let start = at + needle.len();
        // Past the opening tag, so the value is what sits between it and the
        // closing bracket.
        let open = start
            + element[start..]
                .find('>')
                .unwrap_or_else(|| panic!("the {key} element has no opening tag"))
            + 1;
        let end = open
            + element[open..]
                .find('<')
                .unwrap_or_else(|| panic!("the {key} element is not closed"));
        assert_eq!(
            &element[open..end],
            value,
            "{key}: the element carries a different value than Ferroan built"
        );
        element.replace_range(open..end, token);
    }

    /// The fixture's fixed-id CRC block: the pinned library's own sum over the
    /// six arguments both bulk-update call sites fix, so the formula this row's
    /// element uses is pinned against a value the C# wrote.
    #[test]
    fn the_recorded_crc_pins_the_element_crc_formula() {
        let fixture = fixture();
        assert_eq!(
            crate::create_update::inventory_crc(
                6,
                6,
                source_asset(),
                Uuid::nil(),
                recipient(),
                creator(),
                fixed_id(),
                object_folder(),
                crate::create_update::FULL_MASK_PERMISSIONS,
            ),
            fixture.crc.value,
            "the create-update CRC over the fixture's fixed ids"
        );
        // The bulk-update element is the one this row writes, and its call
        // site declares a different mask under the same name. The two recorded
        // sums are the pinned library's own over the same sixteen arguments,
        // so this is what tells them apart: Ferroan's `bulk_update_element`
        // has to carry the second one.
        assert_eq!(
            crate::create_update::inventory_crc(
                6,
                6,
                source_asset(),
                Uuid::nil(),
                recipient(),
                creator(),
                fixed_id(),
                object_folder(),
                crate::create_update::BULK_FULL_MASK_PERMISSIONS,
            ),
            fixture.crc.bulk.value,
            "the bulk-update CRC over the fixture's fixed ids"
        );
        assert_ne!(
            fixture.crc.value, fixture.crc.bulk.value,
            "the two call sites' masks give different sums, so a swapped mask is visible"
        );
        assert_eq!(
            upper_hex(&fixture.crc.value.to_be_bytes()),
            fixture.crc.bytes,
            "the encoder's own bytes for the create-update sum"
        );
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        assert_eq!(
            STANDARD.encode(fixture.crc.value.to_be_bytes()),
            fixture.crc.base64
        );
        // The bulk sum read whole and not only as a number: `bytes` is what
        // the encoder writes and `base64` is what the element's `CRC` field
        // carries, so both are the two forms `assert_element` below compares
        // against and neither is decoration.
        assert_eq!(
            upper_hex(&fixture.crc.bulk.value.to_be_bytes()),
            fixture.crc.bulk.bytes,
            "the encoder's own bytes for the bulk-update sum"
        );
        assert_eq!(
            STANDARD.encode(fixture.crc.bulk.value.to_be_bytes()),
            fixture.crc.bulk.base64,
            "the base64 the element's CRC field carries"
        );
        // The element's own CRC, observed. The rig runs the pin's real
        // `EventQueueGetModule.SendBulkUpdateInventoryItem` and records what its
        // `Enqueue` stored, so every element below is that method's output and not
        // the oracle's transcription of it; its `CRC` field is stripped from the
        // recorded element because it follows the copy id the run drew, and this
        // block is what is left of it. `matched == elements` says the pin's call
        // site passes one uniform mask at all four positions and that the mask is
        // the one `EventQueueGetHandlers.cs` 468 declares — a site passing the
        // item's own masks, or eight hex F, would leave `matched` short and name
        // the case in `mismatched`.
        assert!(
            fixture.crc.element.elements > 0,
            "the recording observed no element at all, so nothing is pinned"
        );
        assert_eq!(
            fixture.crc.element.matched,
            fixture.crc.element.elements,
            "every element the pin wrote carries the bulk mask's sum: {}",
            fixture.crc.element.mismatched.join("; ")
        );
        assert!(
            fixture.crc.element.mismatched.is_empty(),
            "the pin's own elements disagree: {}",
            fixture.crc.element.mismatched.join("; ")
        );
        // `from_str_radix` and not `parse`: the recording spells the mask the way
        // the pin's own source does, with the `0x`, and Rust's decimal parser
        // refuses the prefix rather than reading it.
        let mask = &fixture.crc.element.mask;
        assert!(
            mask.starts_with("0x"),
            "the recording spells the mask in hex: {mask}"
        );
        assert_eq!(
            u32::from_str_radix(&mask[2..], 16).expect("the recorded mask is hexadecimal"),
            crate::create_update::BULK_FULL_MASK_PERMISSIONS,
            "the mask the pin's elements matched is the constant this module passes"
        );
    }

    /// Q941: the placement mask, pinned the same way and for the same reason.
    ///
    /// `Scene.ChangePlacement`'s 682 reaches the two-array overload of
    /// `SendBulkUpdateInventory`, whose 13685-13692 passes
    /// `(uint)PermissionMask.All` at all four permission arguments — a third mask
    /// set, neither of the two [`create_update`](crate::create_update) carries.
    /// The element it enqueues is recorded as `placementBodies` with that `CRC`
    /// stripped to `«crc»`, and the region's replay recomputes it through
    /// `inventory_crc` over [`PLACEMENT_CRC_MASK`](crate::placement::PLACEMENT_CRC_MASK)
    /// before tokenising it — so without this block the assertion is Ferroan's
    /// code against Ferroan's code and the constant could be any of the three
    /// masks below without reddening a test.
    ///
    /// The two halves are the two halves of the finding. `crc.placement` is the
    /// pinned library's own sum over the fixture's fixed ids at the mask, which
    /// is what a wrong constant fails: `AllAndExport` (`0x9e000`, `Util.cs` 87)
    /// and the give's `BulkFullMask` each give a third number and neither is the
    /// recorded one. `crc.placementElement` is the observation of the mask in an
    /// element the pin actually wrote, which is what a wrong reading of the *call
    /// site* fails: 682's writer passed `AllEffective` or the item's own masks and
    /// `matched` would sit below `elements` with the item named in `mismatched`.
    #[test]
    fn the_recorded_placement_crc_pins_the_placement_mask() {
        let fixture = fixture();
        assert_eq!(
            crate::create_update::inventory_crc(
                6,
                6,
                source_asset(),
                Uuid::nil(),
                recipient(),
                creator(),
                fixed_id(),
                object_folder(),
                crate::placement::PLACEMENT_CRC_MASK,
            ),
            fixture.crc.placement.value,
            "the placement CRC over the fixture's fixed ids: Ferroan's sum at \
             `PLACEMENT_CRC_MASK` against the pinned library's at \
             `PermissionMask.All`"
        );
        // Both encoded forms, because `bytes` is what the encoder writes and
        // `base64` is what the element's `CRC` field carries and the replay's
        // `tokenise` compares the second.
        assert_eq!(
            upper_hex(&fixture.crc.placement.value.to_be_bytes()),
            fixture.crc.placement.bytes,
            "the encoder's own bytes for the placement sum"
        );
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        assert_eq!(
            STANDARD.encode(fixture.crc.placement.value.to_be_bytes()),
            fixture.crc.placement.base64,
            "the base64 the placement element's CRC field carries"
        );
        // Three mask sets, three numbers. The two bulk-update ones already differ
        // by `0x20000000`; the placement one is a fourth bit apart from both, so
        // a constant that drifted onto either neighbour is visible here and not
        // only in the sum above.
        assert_ne!(
            fixture.crc.value, fixture.crc.placement.value,
            "the create-update mask and `PermissionMask.All` give different sums"
        );
        assert_ne!(
            fixture.crc.bulk.value, fixture.crc.placement.value,
            "the give's bulk mask and `PermissionMask.All` give different sums, so \
             `BulkFullMask` cannot stand in for the placement mask"
        );
        // The observation half: the three elements the pin's own writer enqueued
        // for 682, each checked against the mask rather than against a number
        // this module chose.
        assert!(
            fixture.crc.placement_element.elements > 0,
            "the recording observed no placement element at all, so the mask is \
             pinned by a sum alone and no element the pin wrote witnesses it"
        );
        assert_eq!(
            fixture.crc.placement_element.matched,
            fixture.crc.placement_element.elements,
            "every placement element the pin wrote carries `PermissionMask.All`'s \
             sum: {}",
            fixture.crc.placement_element.mismatched.join("; ")
        );
        assert!(
            fixture.crc.placement_element.mismatched.is_empty(),
            "the pin's own placement elements disagree: {}",
            fixture.crc.placement_element.mismatched.join("; ")
        );
        // The mask the observation matched is the constant, read out of the
        // recording's own hex spelling of the pin's enum value.
        let mask = &fixture.crc.placement_element.mask;
        assert!(
            mask.starts_with("0x"),
            "the recording spells the mask in hex: {mask}"
        );
        assert_eq!(
            u32::from_str_radix(&mask[2..], 16).expect("the recorded mask is hexadecimal"),
            crate::placement::PLACEMENT_CRC_MASK,
            "the mask the pin's placement elements matched is the constant \
             `placement.rs` passes, and `Util.cs` 86's `PermissionMask.All`"
        );
        // The two element blocks are separate observations of two writers and
        // they matched two different masks. Asserting that keeps the counts apart
        // in the reading: a placement element folded into `element` would leave
        // that block one short of the rows the give writes and this one claiming
        // the give's would put its mask beside `BulkFullMask`'s sum.
        assert_ne!(
            fixture.crc.element.mask, fixture.crc.placement_element.mask,
            "the give's element and the placement element were observed at two \
             masks, and the blocks say which is which"
        );
    }

    /// The row's hand-typed constants against the enums the pin's own assembly
    /// declares. `FOLDER_TYPES` decides whether the scene asks for a folder of
    /// the item's type at all, so a missing or an extra entry would silently
    /// change which given items resolve a type folder; nothing else in the
    /// recording compares the two. `ASSET_TYPE_LINK` and `ASSET_TYPE_LINK_FOLDER`
    /// are the two 1226 compares the item's int against, and the recorded range
    /// of `AssetType` is what makes an int outside it a case worth answering.
    #[test]
    fn the_recorded_enums_pin_the_rows_constants() {
        let enums = fixture().enums;
        // 4: the dialog the circuit dispatches on (`LLClientView.cs` 9126-9149).
        assert_eq!(
            enums.dialog.get("inventoryOffered"),
            Some(&DIALOG_INVENTORY_OFFERED),
            "the dialog the pin names InventoryOffered"
        );
        // Q665: the four dialogs the circuit posts a response on, which the
        // module's own switch answers (`InventoryTransferModule.cs` 274-401).
        // The values come from the pin's enum through the recording, so a
        // constant that disagreed with the assembly fails here.
        for (name, value) in [
            ("inventoryAccepted", DIALOG_INVENTORY_ACCEPTED),
            ("inventoryDeclined", DIALOG_INVENTORY_DECLINED),
            ("taskInventoryAccepted", DIALOG_TASK_INVENTORY_ACCEPTED),
            ("taskInventoryDeclined", DIALOG_TASK_INVENTORY_DECLINED),
        ] {
            assert_eq!(
                enums.dialog.get(name),
                Some(&value),
                "the dialog the pin names {name}"
            );
        }
        // `FolderType` is declared over `sbyte`, so every recorded value fits
        // an `i8`, and `-1` (`None`) is one of the defined values.
        let recorded: BTreeSet<i8> = enums
            .folder_type
            .values()
            .map(|value| value.parse::<i8>().expect("a recorded folder type"))
            .collect();
        assert_eq!(
            recorded.len(),
            enums.folder_type.len(),
            "the recording's folder types are distinct values"
        );
        assert_eq!(
            recorded,
            FOLDER_TYPES.iter().copied().collect(),
            "FOLDER_TYPES is the pin's FolderType, entry for entry"
        );
        // The recording says what `AssetType` is declared over, and the assertion
        // below reads it back rather than this comment asserting it: `sbyte`, in
        // `OpenMetaverse.Types`. 1226 compares the service's own int against
        // `(int)AssetType.Link`, so the two values it compares against are the
        // enum's and not a narrowing of them: an item whose type the service
        // stored outside the enum's range is copied, and the copy's element still
        // carries the `(sbyte)` cast the pin makes at `EventQueueGetHandlers.cs`
        // 501. The enum runs from -2 to 59 over 28 entries.
        let asset = |name: &str| {
            let value = enums
                .asset_type
                .get(name)
                .unwrap_or_else(|| panic!("the recording names {name}"));
            value
                .parse::<i32>()
                .unwrap_or_else(|error| panic!("{name} is not an integer: {error}"))
        };
        assert_eq!(
            asset("Link"),
            i32::from(ASSET_TYPE_LINK),
            "1226's first comparison"
        );
        assert_eq!(
            asset("LinkFolder"),
            i32::from(ASSET_TYPE_LINK_FOLDER),
            "1226's second comparison"
        );
        let types: BTreeSet<i32> = enums
            .asset_type
            .values()
            .map(|value| value.parse::<i32>().expect("a recorded asset type"))
            .collect();
        assert_eq!(
            types.len(),
            enums.asset_type.len(),
            "the asset types are distinct"
        );
        assert_eq!(
            (
                types.len(),
                *types.first().expect("the recording names some"),
                *types.last().expect("the same")
            ),
            (28, -2, 59),
            "AssetType's own range, which is what an int outside it is a case for"
        );
        // What every recorded enum is declared over, and the assembly and version
        // that declare it. The values above cannot show this: a negative member
        // rules out an unsigned type but not `sbyte` against `short` against
        // `int`, and three of the row's casts turn on which. `plan_offer` narrows
        // the bucket's byte with `as i8` because 163 casts it to `AssetType`, and
        // `folder_type_defined` takes that `i8` because 1401 casts it again, so
        // both are the pin's behaviour only while `AssetType` is one signed byte
        // wide; a `short`- or `int`-declared enum would read the byte 200 as 200
        // and not as -56.
        for (name, ty, assembly, version) in [
            ("dialog", "Byte", "OpenMetaverse", "1.2.0.0"),
            ("assetType", "SByte", "OpenMetaverse.Types", "1.2.0.0"),
            ("folderType", "SByte", "OpenMetaverse.Types", "1.2.0.0"),
            ("inventoryType", "SByte", "OpenMetaverse.Types", "1.2.0.0"),
            ("permissionMask", "UInt32", "OpenSim.Framework", "1.3.0.0"),
            ("inventoryItemFlags", "UInt32", "OpenMetaverse", "1.2.0.0"),
        ] {
            let value = enums
                .underlying
                .get(name)
                .unwrap_or_else(|| panic!("the recording does not name {name}"));
            assert_eq!(
                (
                    value.r#type.as_str(),
                    value.assembly.as_str(),
                    value.version.as_deref()
                ),
                (ty, assembly, Some(version)),
                "{name} is declared over {ty} in {assembly} {version}"
            );
        }
        let flag = |name: &str| {
            let value = enums
                .inventory_item_flags
                .get(name)
                .unwrap_or_else(|| panic!("the recording names {name}"));
            value
                .parse::<u32>()
                .unwrap_or_else(|error| panic!("{name} is not an integer: {error}"))
        };
        // The five options 1376 clears, named by the pin's own enum and summed
        // here rather than written as a literal, so a swapped bit fails.
        let cleared = [
            "ObjectOverwriteBase",
            "ObjectOverwriteEveryone",
            "ObjectOverwriteGroup",
            "ObjectOverwriteNextOwner",
            "ObjectOverwriteOwner",
        ];
        assert_eq!(
            OVERWRITE_FLAGS,
            cleared.iter().map(|name| flag(name)).sum::<u32>(),
            "the five cleared options are the pin's five"
        );
        assert_eq!(
            OVERWRITE_FLAGS & flag("ObjectHasMultipleItems"),
            0,
            "bit 21 is ObjectHasMultipleItems and survives the mask"
        );
        // 1372: the slam bit the propagated branch sets.
        assert_eq!(
            flag("ObjectSlamPerm"),
            crate::take::ITEM_FLAG_SLAM_PERM,
            "the bit `copy_item` sets is the one the pin names"
        );
    }

    /// The cut [`text_field`] makes, against the pinned encoder's own output
    /// rather than against literals written beside the function.
    ///
    /// The recording is `tools/give-oracle`'s `text` block: it calls the pin's
    /// `Util.osUTF8Getbytes` at the two destinations `LLClientView.cs` 1206 and
    /// 1211 pass, over eleven inputs — the pair the cases above actually send,
    /// an empty text, a lone NUL, an embedded NUL that is not the end, a field
    /// whose last byte is already one, and the four truncations and character
    /// boundaries the two destinations make interesting. Both call sites take
    /// the position overload (`Util.cs` 2974), which the plain overload at 2958
    /// reaches with `pos` 0, and the position shifts where in the destination
    /// buffer the field lands and not what it holds.
    #[test]
    fn the_recorded_text_cuts_are_the_pinned_encoders() {
        use sha2::{Digest, Sha256};

        // The recorded inputs cut, so this raises both `im.viewer-*` ids. The
        // lock keeps those raises out of
        // `the_three_text_bounds_report_their_cuts`'s counting window.
        let _limits = crate::parcels::limits_lock();

        let text = fixture().text;
        // The two destinations are the call sites' own, so a change to either
        // constant fails here and not only in the bytes below.
        assert_eq!(
            text.name.max, NAME_MAX,
            "LLClientView.cs 1206's destination"
        );
        assert_eq!(
            text.message.max, MESSAGE_MAX,
            "LLClientView.cs 1211's destination"
        );
        assert_eq!(text.name.fields.len(), 11, "every recorded name field");
        assert_eq!(
            text.message.fields.len(),
            text.name.fields.len(),
            "both destinations are recorded over the same inputs"
        );

        for field in &text.name.fields {
            let shown = field.text.replace('\0', "\\0");
            let cut = text_field(&field.text, NAME_MAX, IM_VIEWER_NAME_BYTES);
            assert_eq!(
                cut.len(),
                field.length,
                "{shown:?}: the length the pinned encoder returned"
            );
            assert_eq!(
                upper_hex(&cut),
                field.hex.to_uppercase(),
                "{shown:?}: the bytes the pinned encoder wrote"
            );
        }

        for field in &text.message.fields {
            let shown = field.text.replace('\0', "\\0");
            let cut = text_field(&field.text, MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES);
            assert_eq!(
                cut.len(),
                field.length,
                "{shown:?}: the length the pinned encoder returned"
            );
            let digest = Sha256::digest(cut.as_slice());
            assert_eq!(
                upper_hex(digest.as_slice()),
                field.sha256.to_uppercase(),
                "{shown:?}: the bytes the pinned encoder wrote"
            );
        }
    }

    /// The incoming name decode, against the pinned `Util.FieldToString`'s own
    /// output rather than against literals written beside the function.
    ///
    /// The recording is `tools/give-oracle`'s `fieldToString` block: it calls
    /// the pin's `Util.FieldToString` over the byte arrays a viewer's
    /// `FromAgentName` field can carry — the three inputs the review of Q625
    /// named, the printable branch's other edges, and a field long enough to
    /// make the hex dump run to several rows. `ferroan_protocol`'s
    /// `field_to_string` is the port and the recorded outputs are what it has
    /// to reproduce.
    ///
    /// The dump's row separator is `Environment.NewLine` in the pin and the
    /// host's in the port, so both sides are compared with CRLF folded to LF:
    /// the recording is the Linux pin's and the port follows its own host the
    /// same way the pin does.
    #[test]
    fn the_recorded_field_to_string_is_the_pinned_decoder() {
        let fixture = fixture();
        assert!(
            !fixture.field_to_string.fields.is_empty(),
            "the recording carries no field-to-string inputs"
        );
        for field in &fixture.field_to_string.fields {
            let shown = field.text.replace('\0', "\\0");
            let folded = |text: &str| text.replace("\r\n", "\n");
            assert_eq!(
                folded(&ferroan_protocol::field_to_string(field.text.as_bytes())),
                folded(&field.output),
                "{shown:?}: the string the pinned decoder returned"
            );
        }
    }

    #[test]
    fn every_recorded_offer_replays() {
        // `given-long-name`, `given-wide-name` and `given-mixed-name` carry item
        // text past 255 bytes, so the element this test builds raises
        // `inventory.give-element-text`. The lock keeps those raises out of
        // `the_three_text_bounds_report_their_cuts`'s counting window.
        let _limits = crate::parcels::limits_lock();
        let fixture = fixture();
        assert!(
            fixture.cases.len() >= 30,
            "the recording carries {} cases",
            fixture.cases.len()
        );
        // Q666: the loop below compares whatever the fixture carries, so a case
        // that went missing would drop its comparison and leave this test green.
        // The floor of thirty cannot see that for the two cases this row added,
        // and the giver's alert is the row's whole observable, so both are named
        // here rather than left to a count. The rest of the set is Q625's,
        // Q626's and Q665's and is not this row's to pin.
        for required in ["recipient-absent-send-fails", "folder-absent-send-fails"] {
            assert!(
                fixture.cases.iter().any(|case| case.input.name == required),
                "the recording carries no {required} case, so its off-region \
                 send failure records nothing this test compares"
            );
        }
        for case in &fixture.cases {
            let name = case.input.name.as_str();
            let input = &case.input;
            let expected = &case.expected;
            let offer = plan_offer(&bucket(input));
            // The rig records nothing of its own: it installs the presence
            // before it builds the module (`tools/give-oracle/Program.cs` 361
            // against 364), so `calls` is the module's own sequence and its
            // order is what the recording can show. A case that reaches a
            // service reads the sender's item at 1217 before anything is stored,
            // deleted, queued or sent; the five the module refuses at 163-164,
            // 174, 183 and 221 reach no service at all.
            let calls = expected.calls.as_slice();
            // Q626's folder cases read the folder and its contents before any
            // item, and a folder refusal records `getFolder` — and for the
            // missing root, `rootFolder` — beside the alert, so the item path's
            // "the read comes first" and "a refusal records the alert alone" do
            // not hold for them. The give drive's folder tests carry the folder
            // call order — the plain tree and the single-id bucket against the
            // recording's own `calls` array — and `folder_case` carries the
            // copies, the walk's packets and the message; the
            // store-before-hand-off guard below and the empty-modal-alert guard
            // hold for both paths.
            if !input.give_folder {
                if let Some(read) = calls.iter().position(|call| call == "getItem") {
                    assert_eq!(read, 0, "{name}: the read comes first");
                }
                if calls.is_empty() {
                    assert!(
                        input.bucket_length < BUCKET_MIN,
                        "{name}: an empty recording is a short bucket"
                    );
                } else if !calls.iter().any(|call| call == "getItem") {
                    assert!(
                        calls.len() == 1 && calls[0] == "agentAlert",
                        "{name}: a module refusal records the alert alone"
                    );
                }
            }
            let store = calls.iter().position(|call| call == "addItem");
            for late in [
                "deleteItems",
                "bulkUpdate",
                "recipientMessage",
                "transferSend",
            ] {
                if let Some(at) = calls.iter().position(|call| call == late) {
                    // A late call with no store is the anomaly and not a pass.
                    // The pin stores before any hand-off, so a recording that
                    // shows one of these without an `addItem` ahead of it is not
                    // something the ordering guard can bless; `is_none_or` would
                    // have. Twenty of the 54 cases carry no `addItem` at all:
                    // eighteen are refusals recording an agent alert, with or
                    // without the reads beside it, and the two whose bucket is
                    // shorter than 17 bytes or empty (`bucket-short`,
                    // `bucket-empty`) record nothing at all, 163-164 returning
                    // before the first read. Every one is a refusal, so requiring
                    // the store binds without excluding a case the pin can
                    // produce.
                    match store {
                        Some(stored) => {
                            assert!(stored < at, "{name}: {late} follows the store")
                        }
                        None => panic!("{name}: {late} with no `addItem` ahead of it"),
                    }
                }
            }
            // Q666: the alert an off-region send failure records is an
            // `AlertMessage` (268, through `LLClientView.SendAlertMessage`
            // 3186-3223) and not the modal `AgentAlertMessage` the refusals use
            // (3232-3240), and 260-271 raises no modal alert at all. The two
            // lists are therefore disjoint in a single recording: a case that
            // carries the giver's alert carries no refusal beside it, and a
            // refusal records nothing in `alerts` — the assertion below reads
            // the case's own flag rather than inferring it from the absence.
            if !expected.alerts.is_empty() {
                assert!(
                    expected.agent_alerts.is_empty(),
                    "{name}: the off-region send is not the modal alert"
                );
            }
            for alert in expected.alerts.as_slice() {
                assert_eq!(
                    alert, OFF_REGION_SAVED,
                    "{name}: the off-region alert is the pin's literal"
                );
            }
            // Q666: the alert is the whole observable difference between a failed
            // off-region send and a delivered one, so the replay reads the case's
            // own flag back and compares both lists and the call beside them.
            // Inferred from the alert's absence this would pass on a recording
            // that dropped `transferSend` altogether.
            let saved: Vec<String> = if input.transfer_fails {
                vec![OFF_REGION_SAVED.to_owned()]
            } else {
                Vec::new()
            };
            assert_eq!(expected.alerts, saved, "{name}: the giver's alert");
            assert_eq!(
                expected
                    .calls
                    .iter()
                    .filter(|call| *call == "alert")
                    .count(),
                saved.len(),
                "{name}: the alert is one `SendAlertMessage` call"
            );
            assert_eq!(
                expected
                    .calls
                    .iter()
                    .filter(|call| *call == "transferSend")
                    .count(),
                usize::from(!input.present),
                "{name}: the hand-off is the absent recipient's alone"
            );

            // 166: the recipient is the packet's `ToAgentID`, which the oracle
            // sets to its own recipient uuid — or to the sender's when the case
            // gives to oneself.
            let recipient = if input.self_recipient {
                sender()
            } else {
                recipient()
            };
            let (copy, alert) = match offer {
                Offer::Short => (None, None),
                Offer::Folder(folder) => {
                    // Q626's folder cases replay through `folder_case` below;
                    // they carry the folder bucket and the rig's folder tree.
                    folder_case(input, expected, &folder, recipient, name);
                    continue;
                }
                Offer::ZeroFolder => (None, Some(REFUSE_NO_FOLDER_GIVE.to_owned())),
                Offer::Link => (None, Some(REFUSE_LINK.to_owned())),
                Offer::ZeroItem => (None, Some(REFUSE_NO_ITEM.to_owned())),
                Offer::Item(item_id) => {
                    assert_eq!(item_id, source_item(), "{name}: the bucket's id");
                    item_outcome(input, expected, recipient, name)
                }
            };

            let recorded_alerts: Vec<&str> =
                expected.agent_alerts.iter().map(String::as_str).collect();
            match &alert {
                Some(text) => assert_eq!(recorded_alerts, [text.as_str()], "{name}: the alert"),
                None => assert!(
                    recorded_alerts.is_empty(),
                    "{name}: the recording alerts with {recorded_alerts:?}"
                ),
            }

            let Some(copy) = copy else {
                assert!(
                    expected.added.is_empty() && expected.elements.is_empty(),
                    "{name}: a refused offer stores nothing"
                );
                continue;
            };

            // The stored copy and the bulk-updated one are the same item.
            // `folder-add-fails` and `folder-add-fails-no-copy` are the cases
            // that store twice: the pin's fallback re-resolves the folder and
            // adds the same object again (`Scene.Inventory.cs` 625-652), and
            // the oracle records every `AddItem`. Ferroan's drive stores twice
            // on a refusal the same way (`crates/ferroan-region/src/give_drive.rs`'s
            // `add_inventory_item`), so the last record is the one to compare.
            let stored = if input.add_item_fails {
                assert_eq!(expected.added.len(), 2, "{name}: the fallback added twice");
                assert_eq!(
                    expected.added[0], expected.added[1],
                    "{name}: the same item"
                );
                &expected.added[1]
            } else {
                assert_eq!(expected.added.len(), 1, "{name}: one stored copy");
                &expected.added[0]
            };
            // 238-241: only a recipient in the region is told of the copy.
            assert_eq!(
                expected.bulk_updates.len(),
                usize::from(input.present),
                "{name}: the bulk update"
            );
            assert_item(name, stored, &copy, input);
            if input.present {
                assert_item(name, &expected.bulk_updates[0], &copy, input);
            }
            assert_eq!(
                expected.elements.len(),
                usize::from(input.present),
                "{name}: the queued element"
            );
            if input.present {
                assert_element(name, &expected.elements[0], &copy, recipient, true);
            }
            assert_removed(name, expected, input);
            assert_message(name, expected, &copy, input, recipient);
        }
    }

    /// Q665 (P5.34): every recorded accept or decline replayed through the
    /// pure functions against the recording's own facts — `plan_response`'s
    /// decision over the packet the circuit posts, the call order and the
    /// moves the arms made through the service, the create-update's fields,
    /// the folder walk's transaction and packets, and the forward's
    /// contents. The worker's wire calls are
    /// `crates/ferroan-region/src/response_drive.rs`'s tests and the frame's
    /// delivery `frame.rs`'s, as the offer's split is between here and
    /// `give_drive.rs`.
    #[test]
    fn every_recorded_response_replays() {
        let fixture = fixture();
        // The recording's exact case set, not a floor: every response shape
        // this test compares is covered by exactly one recorded case, so a
        // dropped or renamed case must redden the replay instead of silently
        // dropping its comparison while the test stays green.
        let mut names: Vec<&str> = fixture
            .responses
            .iter()
            .map(|case| case.input.name.as_str())
            .collect();
        let mut expected = [
            "decline-item",
            "accept-item",
            "task-decline-item",
            "task-accept-item",
            "decline-folder",
            "task-accept-folder",
            "decline-no-trash",
            "decline-zero-session",
            "decline-no-trash-zero-session",
            "accept-zero-session",
            "decline-item-already-in-trash",
            "task-accept-item-already-in-destination",
            "decline-folder-already-in-trash",
            "decline-item-missing",
            "task-accept-missing-destination",
            "task-accept-zero-session",
            "task-accept-short-bucket",
            "task-accept-zero-destination",
            "decline-item-giver-absent",
            "decline-item-owned-by-other",
            "task-accept-folder-owned-by-other",
        ];
        names.sort_unstable();
        expected.sort_unstable();
        assert_eq!(names, expected, "the recording's response case set changed");
        // The seed constants the oracle stamps both sections with, read back
        // out of the offer recording's plain case rather than written as
        // literals beside this test.
        let seed = fixture
            .cases
            .iter()
            .find(|case| case.input.name == "given-plain")
            .expect("the fixture carries the plain give");
        let folder_code = |name: &str| {
            fixture
                .enums
                .folder_type
                .get(name)
                .unwrap_or_else(|| panic!("the recording names FolderType.{name}"))
                .parse::<i32>()
                .unwrap_or_else(|error| panic!("FolderType.{name}: {error}"))
        };
        let trash_code = folder_code("Trash");
        let object_code = folder_code("Object");
        for recorded in &fixture.responses {
            let input = &recorded.input;
            let expected = &recorded.expected;
            let name = input.name.as_str();
            // The packet the circuit posts: the acceptor is the recipient —
            // the module's `agentID` — the giver the sender, and the message
            // fields the oracle stamped into the acceptor's reply.
            let packet = ResponsePacket {
                giver: sender(),
                dialog: input.dialog,
                from_name: "Fixture Acceptor".to_owned(),
                message: "here".to_owned(),
                position: [120.0, 130.0, 25.0],
                from_group: false,
                offline: 0,
                session: response_session(input),
                bucket: response_bucket(input),
            };
            let planned = plan_response(&packet);
            // The decision, against what the input's own shape says: the
            // accept's zero session (276-278), the decline pair (344-345,
            // with 387's forward test), the task accept's bucket returns
            // (296-301) and its move (303-341).
            let want = match input.dialog {
                DIALOG_INVENTORY_ACCEPTED if input.zero_session => Response::AcceptZero,
                DIALOG_INVENTORY_ACCEPTED => Response::Accept,
                DIALOG_INVENTORY_DECLINED => Response::Decline { user: true },
                DIALOG_TASK_INVENTORY_DECLINED => Response::Decline { user: false },
                DIALOG_TASK_INVENTORY_ACCEPTED if input.short_bucket || input.zero_destination => {
                    Response::TaskSkip
                }
                DIALOG_TASK_INVENTORY_ACCEPTED => Response::TaskMove {
                    destination: dest_folder(),
                },
                other => panic!("{name}: the fixture carries dialog {other}"),
            };
            assert_eq!(planned, want, "{name}: the decision");
            // The destination the move puts the copy under: the task accept's
            // bucket folder, a decline's Trash.
            let destination = if input.dialog == DIALOG_TASK_INVENTORY_ACCEPTED {
                dest_folder()
            } else {
                trash_folder()
            };
            // The move's principal: the copy's own owner, who is the acceptor
            // unless the case gave the copy another (370, 324, 371).
            let owner = if input.copy_owned_by_other {
                other()
            } else {
                recipient()
            };
            let first_call = format!("folderForType:{trash_code}");
            match &planned {
                Response::AcceptZero => {
                    // 276-278: the arm returned before it read or sent
                    // anything.
                    assert!(
                        expected.calls.is_empty()
                            && expected.agent_alerts.is_empty()
                            && expected.moved.is_empty()
                            && expected.create_updates.is_empty()
                            && expected.callback_ids.is_empty()
                            && expected.bulk_transaction.is_none()
                            && expected.bulk_folder.is_none()
                            && expected.forwarded.is_empty()
                            && expected.transferred.is_empty(),
                        "{name}: the zero accept records nothing"
                    );
                }
                Response::Accept => {
                    // 274-291: no service call at all — `invService` is
                    // assigned (280) and never used — and the forward is the
                    // arm's only act, to the giver when the giver is there
                    // (283-286) and to the transfer module when not (287-291).
                    let forward_call = if input.giver_present {
                        "recipientMessage"
                    } else {
                        "transferSend"
                    };
                    assert_eq!(
                        expected.calls,
                        vec![forward_call.to_owned()],
                        "{name}: the forward is the accept's only call"
                    );
                    assert!(
                        expected.agent_alerts.is_empty()
                            && expected.moved.is_empty()
                            && expected.create_updates.is_empty()
                            && expected.bulk_transaction.is_none()
                            && expected.bulk_folder.is_none(),
                        "{name}: the accept moves nothing and reads nothing"
                    );
                    assert_response_message(
                        name,
                        input,
                        expected,
                        recipient(),
                        sender(),
                        packet.session,
                        &packet.bucket,
                        input.dialog,
                    );
                }
                Response::Decline { user } => {
                    // The refusals end the arm at the alert (351-353,
                    // 356-360): no move, no packets and no forward — not even
                    // the user decline's, whose forward (387) sits past both
                    // returns. The trash read (348) comes before the session
                    // check (355), so a missing trash alerts even with a zero
                    // session.
                    if input.missing_trash || input.zero_session {
                        let alert = if input.missing_trash {
                            TRASH_NOT_FOUND
                        } else {
                            ITEM_OR_FOLDER_NOT_FOUND
                        };
                        assert_eq!(
                            expected.agent_alerts,
                            vec![alert.to_owned()],
                            "{name}: the refusal is the module's alert"
                        );
                        assert_eq!(
                            expected.calls,
                            vec![first_call, "agentAlert".to_owned()],
                            "{name}: the trash read, then the alert"
                        );
                        assert!(
                            expected.moved.is_empty()
                                && expected.create_updates.is_empty()
                                && expected.forwarded.is_empty()
                                && expected.transferred.is_empty(),
                            "{name}: a refusal moves and sends nothing"
                        );
                        continue;
                    }
                    assert!(
                        expected.agent_alerts.is_empty(),
                        "{name}: an admitted decline does not alert"
                    );
                    // The reads (348, 362, 376) and the shape the copy's own
                    // state gives. The folder read (376) answers a copy that
                    // is not an item — found or not, the call is recorded.
                    let mut calls = vec![first_call, "getItem".to_owned()];
                    if input.copy_is_folder || input.missing_copy {
                        calls.push("getFolder".to_owned());
                    }
                    let moved: Vec<String>;
                    if input.missing_copy {
                        moved = Vec::new();
                    } else if input.copy_is_folder {
                        if !input.already_in_place {
                            calls.push("moveFolder".to_owned());
                            moved =
                                vec![format!("moveFolder:{}:{}:{}", copy(), destination, owner)];
                        } else {
                            moved = Vec::new();
                        }
                        // The walk runs whenever the folder was found (384),
                        // in place or not.
                        calls.extend([
                            "bulkUpdate".to_owned(),
                            "bulkUpdateFolder".to_owned(),
                            "getFolderContent".to_owned(),
                        ]);
                    } else {
                        if !input.already_in_place {
                            calls.push("moveItems".to_owned());
                            calls.push("createUpdate".to_owned());
                            moved = vec![format!("moveItems:{}:{}:{}", owner, copy(), destination)];
                        } else {
                            moved = Vec::new();
                        }
                    }
                    // 387-399: only the user decline forwards, and the giver's
                    // presence picks the route (388-400).
                    if *user {
                        calls.push(if input.giver_present {
                            "recipientMessage".to_owned()
                        } else {
                            "transferSend".to_owned()
                        });
                    }
                    assert_eq!(expected.calls, calls, "{name}: the call order");
                    assert_eq!(expected.moved, moved, "{name}: the move");
                    if expected.create_updates.is_empty() {
                        assert!(
                            input.missing_copy || input.copy_is_folder || input.already_in_place,
                            "{name}: the item branch moved without a create-update"
                        );
                        assert!(
                            expected.callback_ids.is_empty(),
                            "{name}: no create-update, no callback"
                        );
                    } else {
                        assert_eq!(
                            expected.create_updates.len(),
                            1,
                            "{name}: one create-update"
                        );
                        assert_eq!(
                            expected.callback_ids,
                            vec![0],
                            "{name}: the callback id the arm passes (371)"
                        );
                        assert_create_update(
                            name,
                            &expected.create_updates[0],
                            copy(),
                            destination,
                            owner,
                            &seed.input,
                        );
                    }
                    if input.copy_is_folder && !input.missing_copy {
                        assert_response_walk(name, expected, destination, recipient(), object_code);
                    } else {
                        assert!(
                            expected.bulk_transaction.is_none() && expected.bulk_folder.is_none(),
                            "{name}: no walk outside the folder branch"
                        );
                    }
                    if *user {
                        assert_response_message(
                            name,
                            input,
                            expected,
                            recipient(),
                            sender(),
                            packet.session,
                            &packet.bucket,
                            input.dialog,
                        );
                    } else {
                        assert!(
                            expected.forwarded.is_empty() && expected.transferred.is_empty(),
                            "{name}: the task decline does not forward (387)"
                        );
                    }
                }
                Response::TaskSkip => {
                    // 296-301: the arm returned before it read anything.
                    assert!(
                        expected.calls.is_empty()
                            && expected.agent_alerts.is_empty()
                            && expected.moved.is_empty()
                            && expected.create_updates.is_empty()
                            && expected.callback_ids.is_empty()
                            && expected.bulk_transaction.is_none()
                            && expected.bulk_folder.is_none()
                            && expected.forwarded.is_empty()
                            && expected.transferred.is_empty(),
                        "{name}: the skip records nothing"
                    );
                }
                Response::TaskMove { destination } => {
                    assert_eq!(
                        *destination,
                        dest_folder(),
                        "{name}: the bucket's destination"
                    );
                    if input.missing_destination || input.zero_session {
                        // 305-313: the destination read (305) comes first,
                        // then the silent returns — the missing destination
                        // (307-308) before the session check (310-312), which
                        // comes before the copy read (314).
                        assert_eq!(
                            expected.calls,
                            vec!["getFolder".to_owned()],
                            "{name}: the destination read alone"
                        );
                        assert!(
                            expected.moved.is_empty()
                                && expected.create_updates.is_empty()
                                && expected.callback_ids.is_empty()
                                && expected.bulk_folder.is_none()
                                && expected.forwarded.is_empty()
                                && expected.transferred.is_empty(),
                            "{name}: the silent return moves and sends nothing"
                        );
                        continue;
                    }
                    assert!(
                        expected.agent_alerts.is_empty(),
                        "{name}: the task accept never alerts"
                    );
                    let mut calls = vec!["getFolder".to_owned(), "getItem".to_owned()];
                    if input.copy_is_folder || input.missing_copy {
                        // 330: the folder read answers a copy that is not an
                        // item — found or not, the call is recorded.
                        calls.push("getFolder".to_owned());
                    }
                    let moved: Vec<String>;
                    if input.missing_copy {
                        moved = Vec::new();
                    } else if input.copy_is_folder {
                        if !input.already_in_place {
                            calls.push("moveFolder".to_owned());
                            moved =
                                vec![format!("moveFolder:{}:{}:{}", copy(), destination, owner)];
                        } else {
                            moved = Vec::new();
                        }
                        // 339: the walk runs whenever the folder was found,
                        // in place or not.
                        calls.extend([
                            "bulkUpdate".to_owned(),
                            "bulkUpdateFolder".to_owned(),
                            "getFolderContent".to_owned(),
                        ]);
                    } else if !input.already_in_place {
                        calls.push("moveItems".to_owned());
                        calls.push("createUpdate".to_owned());
                        moved = vec![format!("moveItems:{}:{}:{}", owner, copy(), destination)];
                    } else {
                        moved = Vec::new();
                    }
                    assert_eq!(expected.calls, calls, "{name}: the call order");
                    assert_eq!(expected.moved, moved, "{name}: the move");
                    if expected.create_updates.is_empty() {
                        assert!(
                            expected.callback_ids.is_empty(),
                            "{name}: no create-update, no callback"
                        );
                    } else {
                        assert_eq!(
                            expected.create_updates.len(),
                            1,
                            "{name}: one create-update"
                        );
                        assert_eq!(
                            expected.callback_ids,
                            vec![0],
                            "{name}: the callback id the arm passes (325)"
                        );
                        assert_create_update(
                            name,
                            &expected.create_updates[0],
                            copy(),
                            *destination,
                            owner,
                            &seed.input,
                        );
                    }
                    if input.copy_is_folder && !input.missing_copy {
                        assert_response_walk(
                            name,
                            expected,
                            *destination,
                            recipient(),
                            object_code,
                        );
                    } else {
                        assert!(
                            expected.bulk_transaction.is_none() && expected.bulk_folder.is_none(),
                            "{name}: no walk outside the folder branch"
                        );
                    }
                    // 294-342 never forwards: the task accept sends no message
                    // of either kind.
                    assert!(
                        expected.forwarded.is_empty() && expected.transferred.is_empty(),
                        "{name}: the task accept sends no message"
                    );
                }
                Response::Unhandled => {
                    panic!("{name}: the fixture carries no unhandled dialog");
                }
            }
        }
    }

    /// Q854 (P5.101): one recorded read-back row, over the names
    /// `GenerateBulkUpdateItemDataBlock` carries it (`Scene.cs` 2843-2859
    /// routes an `InventoryItemBase` to the event queue's element builder, and
    /// the oracle's `DescribeFolderItem` at `tools/give-oracle/Program.cs` 1342
    /// records the same fields under those names). This is the row the region's
    /// worker builds from a `GETITEM` answer —
    /// `crates/ferroan-region/src/inventory_ops_drive.rs`'s
    /// `a_recorded_move_makes_one_move_call_then_one_read_back_per_block` proves
    /// that half field by field — so the element below is the one that row
    /// produces.
    fn move_row_to_copy(row: &RecordedFolderItem) -> GiveCopy {
        GiveCopy {
            id: row.item_id,
            owner: row.owner,
            asset_id: row.asset_id,
            name: row.name.clone(),
            description: row.description.clone(),
            asset_type: row.asset_type,
            inv_type: row.inv_type,
            folder: row.folder,
            flags: row.flags,
            creator_id: row.creator_id.to_string(),
            // The row carries no creator data: `DescribeFolderItem` does not
            // record one and the element writes no `CreatorData` key, so the
            // read-back's own empty element is what the service held.
            creator_data: String::new(),
            base_permissions: row.base_mask,
            current_permissions: row.owner_mask,
            next_permissions: row.next_mask,
            everyone_permissions: row.everyone_mask,
            group_permissions: row.group_mask,
            group_id: row.group_id,
            group_owned: row.group_owned,
            sale_price: row.sale_price,
            // `InventoryItemBase.SaleType` is a `byte` (345) and the client
            // stores it as an `int`, which is the narrowing the element's
            // `AddElem` overloads do.
            sale_type: row.sale_type as u8,
            creation_date: row.creation_date,
            experience_id: Uuid::nil(),
        }
    }

    /// Q854 (P5.101): every recorded inventory move replayed against the
    /// recording's own facts — the blocks the packet carried, the rows the
    /// pinned `Scene.MoveInventoryItem` (`Scene.Inventory.cs` 1685-1700) read
    /// back, and the `BulkUpdateInventory` element each row produced on the
    /// mover's viewer, byte for byte with the four tokens asserted rather than
    /// substituted.
    ///
    /// The other halves are proved where they run: the decode from the wire
    /// packet to the job is `crates/ferroan-client/src/circuit_tests.rs`'s, and
    /// the worker's calls, principal and ordering are
    /// `crates/ferroan-region/src/inventory_ops_drive.rs`'s, as the offer's and
    /// the response's splits are between here, `give_drive.rs` and
    /// `response_drive.rs`.
    #[test]
    fn every_recorded_move_replays() {
        let fixture = fixture();
        // The recording's exact case set, not a floor: every move shape this
        // test compares is covered by exactly one recorded case, so a dropped
        // or renamed case must redden the replay instead of silently dropping
        // its comparison while the test stays green.
        let mut names: Vec<&str> = fixture
            .moves
            .iter()
            .map(|case| case.input.name.as_str())
            .collect();
        let mut expected = [
            "move-two-items",
            "move-missing-row",
            "move-refused",
            "move-no-blocks",
        ];
        expected.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, expected, "the fixture's move cases");

        for case in &fixture.moves {
            let name = case.input.name.as_str();
            // 10535: `new InventoryItemBase(datablock.ItemID, c.m_agentId)` —
            // the owner is the circuit's agent, and 1686-1687 give that same
            // agent to `MoveItems` and to every read-back. No block names an
            // agent, so the job's actor is the mover's and not a field the
            // viewer controls.
            let job = MoveJob {
                actor: sender(),
                items: case
                    .input
                    .items
                    .iter()
                    .map(|block| MoveItem {
                        id: block.id,
                        folder: block.folder,
                        name: block.name.clone(),
                    })
                    .collect(),
                // No place in the bound: this test reads the recording's blocks
                // and not the frame's admission, and the frame is what reserves
                // one.
                slot: MoveSlot::none(),
            };
            assert_eq!(job.actor, sender(), "{name}: the mover");
            // Nothing asserts `job.items` against `case.input.items` here:
            // the job is built from those blocks four lines above, so the
            // two would be one expression and the comparison could never
            // fail. The recording's witness of the job's blocks is the
            // `moved` lines below, which name the item and the destination
            // per block in packet order. The packet's own `NewName` is in
            // no expected field, because the connector reads only `ID` and
            // `Folder` (docs/found/Q854.md), and the decode that carries it
            // is `crates/ferroan-client/src/circuit_tests.rs`'s.
            // The recording's own call order, cross-checked against the blocks
            // and the rows: 1691 one `MoveItems` for the whole list, 1694-1699
            // one `GetItem` per block and one send per row that came back. The
            // pin makes the move call whatever the list holds, including the
            // empty one; Ferroan skips it there, which the region's
            // `a_packet_with_no_blocks_makes_no_call` records as the divergence.
            let calls = |wanted: &str| {
                case.expected
                    .calls
                    .iter()
                    .filter(|call| call.as_str() == wanted)
                    .count()
            };
            assert_eq!(calls("moveItems"), 1, "{name}: the pin moves once");
            assert_eq!(
                calls("getItem"),
                job.items.len(),
                "{name}: one read-back per block"
            );
            assert_eq!(
                calls("bulkUpdate"),
                case.expected.bulk_updates.len(),
                "{name}: one send per row"
            );
            // 1691-1694: the answer is discarded and the read-backs run
            // whatever it said, so a refusal makes the same calls and reads the
            // same rows back as the move it refused.
            if case.input.move_refused {
                let served = fixture
                    .moves
                    .iter()
                    .find(|other| other.input.name == "move-two-items")
                    .expect("the fixture carries the served two-block move");
                assert_eq!(
                    case.expected.calls, served.expected.calls,
                    "{name}: a refusal changes no call"
                );
                assert_eq!(
                    case.expected
                        .bulk_updates
                        .iter()
                        .map(|row| row.item_id)
                        .collect::<Vec<_>>(),
                    served
                        .expected
                        .bulk_updates
                        .iter()
                        .map(|row| row.item_id)
                        .collect::<Vec<_>>(),
                    "{name}: a refusal reads the same rows back"
                );
            }
            // The move lines name the mover as their principal, and one per
            // block, so a packet cannot move a list it did not carry.
            assert_eq!(
                case.expected.moved.len(),
                job.items.len(),
                "{name}: one move line per block"
            );
            for (line, block) in case.expected.moved.iter().zip(&job.items) {
                let mut parts = line.split(':');
                assert_eq!(parts.next(), Some("moveItems"), "{name}: the call");
                assert_eq!(
                    parts.next().and_then(|text| Uuid::parse_str(text).ok()),
                    Some(sender()),
                    "{name}: the principal"
                );
                assert_eq!(
                    parts.next().and_then(|text| Uuid::parse_str(text).ok()),
                    Some(block.id),
                    "{name}: the moved item"
                );
                assert_eq!(
                    parts.next().and_then(|text| Uuid::parse_str(text).ok()),
                    Some(block.folder),
                    "{name}: the destination"
                );
                assert!(parts.next().is_none(), "{name}: a move line has four terms");
            }
            // 1696-1698: one row and one element per block the service had, and
            // nothing for a block it had nothing for — the rig's `Missing` list.
            assert_eq!(
                case.expected.bulk_updates.len(),
                case.expected.elements.len(),
                "{name}: one element per row"
            );
            assert_eq!(
                case.expected.bulk_updates.len() + case.input.missing.len(),
                job.items.len(),
                "{name}: every block is served or missing"
            );
            for (row, element) in case
                .expected
                .bulk_updates
                .iter()
                .zip(&case.expected.elements)
            {
                let copy = move_row_to_copy(row);
                assert!(
                    !case.input.missing.contains(&row.item_id),
                    "{name}: a missing block has no row"
                );
                // The element the mover's viewer was sent, over the row the
                // service held: byte for byte, with the item's id, the
                // transaction, the stamp and the CRC asserted against what
                // Ferroan built and then replaced with the recording's token.
                assert_element(name, element, &copy, sender(), false);
            }
        }
    }

    /// Q855 (P5.102): every recorded removal replayed against the recording's own
    /// facts — the ids each packet carried, which of the two scene methods the
    /// packet's handlers raise, and the `DeleteFolders` and `DeleteItems` calls
    /// the pinned scene made with them, one line per id in packet order.
    ///
    /// The other halves are proved where they run: the decode from the wire
    /// packet to the job is `crates/ferroan-client/src/circuit_tests.rs`'s, the
    /// frame's admission and bound are `crates/ferroan-scene/src/frame.rs`'s, and
    /// the worker's requests, its nil-folder rule and the two divergences are
    /// `crates/ferroan-region/src/inventory_ops_drive.rs`'s. What only this
    /// recording can witness is that the pin's two scene methods take the whole
    /// list, check no id, and send the viewer nothing.
    #[test]
    fn every_recorded_removal_replays() {
        let fixture = fixture();
        // The recording's exact case set and not a floor, for the reason the move
        // replay above states: a dropped or renamed case must redden the replay
        // instead of silently dropping its comparison while the test stays green.
        let mut names: Vec<&str> = fixture
            .removals
            .iter()
            .map(|case| case.input.name.as_str())
            .collect();
        let mut expected = [
            "remove-two-folders-and-two-items",
            "remove-items-only",
            "remove-folders-only",
            "remove-a-nil-folder-id",
            "remove-no-ids",
        ];
        expected.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, expected, "the fixture's removal cases");

        for case in &fixture.removals {
            let name = case.input.name.as_str();
            // The call order is the order the packet's handlers raise the two
            // events: folders first (10584) and the items after (10589), with one
            // list cleared between them (10586). A packet that raises one event
            // makes one call, and 284 makes both — one call per list and not one
            // per id, which is what `removed` below counts.
            let mut wanted = Vec::new();
            if case.input.raise_folder {
                wanted.push("deleteFolders".to_owned());
            }
            if case.input.raise_item {
                wanted.push("deleteItems".to_owned());
            }
            assert_eq!(
                case.expected.calls, wanted,
                "{name}: one call per event the packet raises, folders first"
            );

            // One line per id, in packet order, so a packet cannot delete a list
            // it did not carry.
            let parsed = case
                .expected
                .removed
                .iter()
                .map(|line| {
                    let mut parts = line.split(':');
                    let verb = parts
                        .next()
                        .unwrap_or_else(|| panic!("{name}: a removed line names a call"));
                    let principal = parts
                        .next()
                        .and_then(|text| Uuid::parse_str(text).ok())
                        .unwrap_or_else(|| panic!("{name}: a removed line names a principal"));
                    let id = parts
                        .next()
                        .and_then(|text| Uuid::parse_str(text).ok())
                        .unwrap_or_else(|| panic!("{name}: a removed line names an id"));
                    assert!(
                        parts.next().is_none(),
                        "{name}: a removed line has three terms"
                    );
                    (verb.to_owned(), principal, id)
                })
                .collect::<Vec<_>>();
            // 1862 and 1874: both methods read `remoteClient.AgentId`, and
            // neither handler reads an id past `NeedValidateIDs`, so every line
            // names the circuit's agent and none names one the packet carried.
            for (_, principal, _) in &parsed {
                assert_eq!(
                    *principal,
                    sender(),
                    "{name}: the circuit's agent and not an id the packet named"
                );
            }
            let mut ids = Vec::new();
            if case.input.raise_folder {
                for id in &case.input.folders {
                    ids.push(("deleteFolders".to_owned(), *id));
                }
            }
            if case.input.raise_item {
                for id in &case.input.items {
                    ids.push(("deleteItems".to_owned(), *id));
                }
            }
            let served = parsed
                .iter()
                .map(|(verb, _, id)| (verb.clone(), *id))
                .collect::<Vec<_>>();
            assert_eq!(served, ids, "{name}: one line per id, in packet order");

            // The pin checks no id, so the recording carries the nil one the
            // viewer sent and the service's trash walk is what passes it over
            // (`XInventoryService.cs` 608-609), silently: the loop's one log line
            // at 610 is commented out. Ferroan's worker filters it out before the
            // call and reports it under `inventory.remove-nil-folder`, which
            // `docs/found/Q855.md` records and the region's replay asserts.
            let recorded_nils = parsed
                .iter()
                .filter(|(verb, _, id)| verb == "deleteFolders" && id.is_nil())
                .count();
            assert_eq!(
                recorded_nils,
                case.input.folders.iter().filter(|id| id.is_nil()).count(),
                "{name}: the pin's recording carries every nil folder id the packet sent"
            );
        }
    }

    /// Q854 (P5.101), packet 271 (`ChangeInventoryItemFlags`, Unencoded): dead
    /// at the pin. `Scene.SubscribeToClientInventoryEvents`
    /// (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3670-3690) binds the
    /// events recorded here and not `OnChangeInventoryItemFlags`, so
    /// `LLClientView.HandleChangeInventoryItemFlags` (11647-11655) finds no
    /// subscriber, returns, and no viewer is told of a change. Ferroan's parity
    /// answer is no arm for the packet, and the claim is checkable only against
    /// the recording: a pin move that subscribes the event changes this array
    /// and reddens this test, where a grep beside the code would not.
    #[test]
    fn the_recorded_subscriptions_leave_the_flags_packet_unbound() {
        let fixture = fixture();
        let bound: BTreeSet<&str> = fixture
            .inventory_subscriptions
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(
            bound.len(),
            fixture.inventory_subscriptions.len(),
            "the oracle sorted the list without a repeat"
        );
        // 3672-3689: eighteen `+=` bindings, and the count is the claim — a
        // nineteenth would be a subscription this test has to answer.
        assert_eq!(bound.len(), 18, "the events 3670-3690 binds");
        for event in &bound {
            assert!(
                event.starts_with("On"),
                "a recorded subscription is an IClientAPI event: {event}"
            );
        }
        // Four of the five packets the row (P5.101) names have their event
        // bound here: the move, the update, the copy and the link. Only the
        // move is ported, so the other three are live gaps rather than parity —
        // the pin binds their events and a viewer sending them is answered. The
        // fifth, the flags packet, has no event bound at all, asserted absent
        // below, which is why Ferroan has no arm for it either.
        for event in [
            "OnMoveInventoryItem",
            "OnUpdateInventoryItem",
            "OnCopyInventoryItem",
        ] {
            assert!(bound.contains(event), "the pin binds {event}");
        }
        assert!(
            bound.contains("OnLinkInventoryItem"),
            "the pin binds the link event too, though no handler port yet"
        );
        assert!(
            !bound.contains("OnChangeInventoryItemFlags"),
            "the flags packet is dead at the pin"
        );
    }

    /// The bucket the response oracle built into the acceptor's packet
    /// (`tools/give-oracle/Program.cs`'s `ResponseBucket`): a decline or an
    /// accept forwards the three plain bytes unchanged; the task accept's
    /// sixteen name the destination folder, or the short and zero shapes the
    /// arm's own returns answer (296-301).
    fn response_bucket(input: &ResponseInput) -> Vec<u8> {
        if input.dialog != DIALOG_TASK_INVENTORY_ACCEPTED {
            return vec![0x06, 0xAA, 0xBB];
        }
        if input.short_bucket {
            return vec![0x06, 0xAA];
        }
        if input.zero_destination {
            return vec![0; TASK_BUCKET_MIN];
        }
        let mut bucket = vec![0u8; TASK_BUCKET_MIN];
        bucket.copy_from_slice(dest_folder().as_bytes());
        bucket
    }

    /// The session id the response oracle stamped: the copy's id, or the zero
    /// uuid the zero-session cases carry (276, 310, 355).
    fn response_session(input: &ResponseInput) -> Uuid {
        if input.zero_session {
            Uuid::nil()
        } else {
            copy()
        }
    }

    /// Q665: one recorded forward against the message `response_message`
    /// rebuilds. The giver in the region received it directly (283-286,
    /// 390-394); one outside was handed to the transfer module (287-291,
    /// 396-400). Both are the same message — the arms forward `im`
    /// unchanged — so the comparison is the same either way.
    #[allow(clippy::too_many_arguments)]
    fn assert_response_message(
        name: &str,
        input: &ResponseInput,
        expected: &ResponseExpected,
        actor: Uuid,
        giver: Uuid,
        session: Uuid,
        bucket: &[u8],
        dialog: u8,
    ) {
        let recorded = if input.giver_present {
            assert!(
                expected.transferred.is_empty(),
                "{name}: a giver in the region is not handed to the transfer module"
            );
            assert_eq!(expected.forwarded.len(), 1, "{name}: one forwarded message");
            &expected.forwarded[0]
        } else {
            assert!(
                expected.forwarded.is_empty(),
                "{name}: an absent giver is not sent to directly"
            );
            assert_eq!(expected.transferred.len(), 1, "{name}: one transferred");
            &expected.transferred[0]
        };
        let job = ResponseJob {
            actor,
            giver,
            dialog,
            session,
            destination: None,
            forward: Some(ForwardMessage {
                from_name: "Fixture Acceptor".to_owned(),
                message: "here".to_owned(),
                position: [120.0, 130.0, 25.0],
                from_group: false,
                offline: 0,
                bucket: bucket.to_vec(),
                timestamp: 1_700_000_456,
            }),
        };
        let forward = job.forward.as_ref().expect("the forward is built");
        let message = response_message(&job, forward, pinned("000000000060"), 4242);
        // The recorded message is the packet's own fields as the pin's
        // GridInstantMessage carried them: the acceptor sent it, the giver is
        // its address, and the dialog, session id, offline byte and bucket
        // are the packet's and not rewrites — the offer's rewrite at
        // 250-262 is the offer's alone.
        assert_eq!(recorded.from_agent_id, actor.to_string(), "{name}: from");
        assert_eq!(
            recorded.from_agent_name, "Fixture Acceptor",
            "{name}: the name passes through"
        );
        assert_eq!(recorded.to_agent_id, giver.to_string(), "{name}: to");
        assert_eq!(
            recorded.dialog, dialog,
            "{name}: the dialog is carried through"
        );
        assert!(!recorded.from_group, "{name}: group");
        assert_eq!(recorded.message, "here", "{name}: message");
        assert_eq!(
            recorded.session_id,
            session.to_string(),
            "{name}: the session id is the copy's"
        );
        assert_eq!(recorded.offline, 0, "{name}: offline");
        assert_eq!(recorded.position, [120.0, 130.0, 25.0], "{name}: position");
        assert_eq!(
            recorded.binary_bucket,
            upper_hex(bucket),
            "{name}: the bucket is forwarded unchanged"
        );
        assert_eq!(
            recorded.bucket_length,
            bucket.len(),
            "{name}: the bucket length"
        );
        assert_eq!(
            recorded.parent_estate_id, 4242,
            "{name}: the estate id the pin's scene carried"
        );
        assert_eq!(
            recorded.region_id,
            pinned("000000000060").to_string(),
            "{name}: the region id"
        );
        assert!(recorded.timestamp_set, "{name}: the stamp is set");
        // The Rust rebuild carries the same facts: the acceptor is the
        // message's agent (1183's zero session id beside it), the giver its
        // address, and the two text fields are the pinned encoder's over the
        // recorded strings.
        assert_eq!(
            message.agent_data.agent_id, actor,
            "{name}: the agent is the acceptor"
        );
        assert_eq!(
            message.agent_data.session_id,
            Uuid::nil(),
            "{name}: the agent block's session id is zero"
        );
        assert_eq!(
            message.message_block.to_agent_id, giver,
            "{name}: the address is the giver"
        );
        assert_eq!(message.message_block.dialog, dialog, "{name}: the dialog");
        assert_eq!(message.message_block.id, session, "{name}: the session id");
        assert_eq!(
            message.message_block.offline, 0,
            "{name}: the offline byte passes through"
        );
        assert_eq!(
            message.message_block.parent_estate_id, 4242,
            "{name}: the estate"
        );
        assert_eq!(
            message.message_block.region_id,
            pinned("000000000060"),
            "{name}: the region"
        );
        assert_eq!(
            message.message_block.binary_bucket, bucket,
            "{name}: the bucket"
        );
        assert_eq!(
            message.message_block.timestamp, 1_700_000_456,
            "{name}: the stamp"
        );
        // The pin's GridInstantMessage holds the group flag and the sender's
        // position too — the template's `FromGroup BOOL` and `Position
        // LLVector3` — and the rebuild copies both from the forward, so the
        // replay compares them against the recording beside the other
        // rebuilt fields: dropping either in `response_message` reddens here.
        assert_eq!(
            message.message_block.from_group, recorded.from_group,
            "{name}: the group flag is the recording's"
        );
        assert_eq!(
            message.message_block.position.to_array(),
            recorded.position,
            "{name}: the position is the recording's"
        );
        assert_eq!(
            message.message_block.from_agent_name,
            text_field(&recorded.from_agent_name, NAME_MAX, IM_VIEWER_NAME_BYTES),
            "{name}: the name through the pinned cut"
        );
        assert_eq!(
            message.message_block.message,
            text_field(&recorded.message, MESSAGE_MAX, IM_VIEWER_MESSAGE_BYTES),
            "{name}: the message through the pinned cut"
        );
    }

    /// Q665: the create-update the item branch handed the viewer (371, 325):
    /// the copy itself — the seed constants the oracle stamped, read back out
    /// of the offer recording's plain case — under the folder the move put it
    /// in. Every field but the folder is the copy's own; a rewrite that
    /// touched a mask, an id or the creation date fails here.
    fn assert_create_update(
        name: &str,
        cu: &RecordedFolderItem,
        item: Uuid,
        folder: Uuid,
        owner: Uuid,
        seed: &Input,
    ) {
        assert_eq!(cu.item_id, item, "{name}: the moved copy");
        assert_eq!(cu.asset_id, source_asset(), "{name}: the asset");
        assert_eq!(cu.creator_id, creator(), "{name}: the creator");
        assert_eq!(cu.folder, folder, "{name}: the folder the move put it in");
        assert_eq!(
            cu.owner, owner,
            "{name}: the owner the move's principal was"
        );
        assert_eq!(cu.group_id, Uuid::nil(), "{name}: the group");
        assert!(!cu.group_owned, "{name}: not group-owned");
        assert_eq!(cu.name, "Copy", "{name}: the name");
        assert_eq!(cu.description, "a description", "{name}: the description");
        assert_eq!(cu.inv_type, seed.item_inv_type, "{name}: the inv type");
        assert_eq!(cu.asset_type, seed.item_type, "{name}: the asset type");
        assert_eq!(
            cu.sale_type,
            i32::from(seed.sale_type),
            "{name}: the sale type"
        );
        assert_eq!(cu.sale_price, seed.sale_price, "{name}: the sale price");
        assert_eq!(cu.base_mask, seed.item_base, "{name}: the base mask");
        assert_eq!(cu.owner_mask, seed.item_current, "{name}: the owner mask");
        assert_eq!(
            cu.everyone_mask, seed.item_everyone,
            "{name}: the everyone mask"
        );
        assert_eq!(cu.next_mask, seed.item_next, "{name}: the next mask");
        assert_eq!(cu.group_mask, seed.item_group, "{name}: the group mask");
        assert_eq!(cu.flags, seed.item_flags, "{name}: the flags");
        assert_eq!(
            cu.creation_date, 1_700_000_000,
            "{name}: the creation date, the oracle's fixed stamp"
        );
    }

    /// Q665: the folder branch's walk, reproduced. The copy is empty — the
    /// case seeded nothing inside it — so the walk is the one packet its root
    /// block makes, with the parent the move put it under, under the
    /// transaction the arm passed: the folder's own id (384, 339).
    fn assert_response_walk(
        name: &str,
        expected: &ResponseExpected,
        destination: Uuid,
        actor: Uuid,
        object_code: i32,
    ) {
        let rows = expected
            .bulk_folder
            .as_deref()
            .unwrap_or_else(|| panic!("{name}: the folder branch recorded no walk"));
        assert_eq!(
            expected.bulk_transaction.as_deref(),
            Some(copy().to_string().as_str()),
            "{name}: the walk's transaction is the folder's own id"
        );
        let root = PushFolder {
            id: copy(),
            parent: destination,
            type_: object_code as i8,
            name: "Copy Folder".to_owned(),
        };
        let transaction = rows
            .first()
            .expect("the walk recorded a packet")
            .transaction;
        let packets = folder_packets(actor, &root, &mut RecordedTree(HashMap::new()), transaction);
        assert_eq!(
            packets.len(),
            rows.len(),
            "{name}: the walk sent a different number of packets than the pin recorded"
        );
        for (index, (got, row)) in packets.iter().zip(rows).enumerate() {
            assert_walk_packet(name, index, row, got);
        }
    }

    /// The scene's half of one admitted item: the copy, or the refusal. The
    /// two refusals the worker produces — a missing item and a folder neither
    /// lookup found — are mapped here to the text they post, because the
    /// recording carries the alert and not which side raised it;
    /// `give_drive`'s test is what pins their order against the service.
    fn item_outcome(
        input: &Input,
        expected: &Expected,
        recipient: Uuid,
        name: &str,
    ) -> (Option<GiveCopy>, Option<String>) {
        if input.missing_item {
            assert!(
                expected.added.is_empty(),
                "{name}: a missing item stores nothing"
            );
            return (None, Some(refuse_item_not_found(source_item())));
        }
        let source = GiveSource {
            asset_id: source_asset(),
            name: input.item_name.clone(),
            description: input.item_description.clone(),
            asset_type: input.item_type,
            inv_type: input.item_inv_type,
            current_permissions: input.item_current,
            next_permissions: input.item_next,
            everyone_permissions: input.item_everyone,
            base_permissions: input.item_base,
            group_permissions: input.item_group,
            flags: input.item_flags,
            creator_id: creator().to_string(),
            creator_data: String::new(),
            owner: if input.owned_by_other {
                pinned("000000000003")
            } else {
                sender()
            },
            experience_id: Uuid::nil(),
        };
        let draw = CopyInput {
            recipient,
            sender: sender(),
            folder: Uuid::nil(),
            propagate: input.propagate,
            bypass: input.bypass,
            id: Uuid::from_u128(0x625),
            creation_date: 1_700_000_123,
        };
        match copy_item(&source, &draw) {
            Err(text) => {
                assert!(
                    expected.added.is_empty(),
                    "{name}: a refused copy stores nothing"
                );
                (None, Some(text))
            }
            Ok(mut copy) => {
                // 1398-1421: the folder the copy lands in. The recording says
                // which one, so this reads it rather than re-deriving it.
                copy.folder = if expected.added.is_empty() {
                    assert!(
                        input.no_folder_for_type && input.no_root_folder,
                        "{name}: the recording stores no copy"
                    );
                    Uuid::nil()
                } else {
                    let folder = Uuid::parse_str(&expected.added[0].folder)
                        .unwrap_or_else(|_| panic!("{}: the recorded folder", name));
                    // The two folders the oracle's service serves, so a copy
                    // that landed anywhere else would mean Ferroan resolved a
                    // folder the recording never offered.
                    assert!(
                        folder == object_folder() || folder == root_folder(),
                        "{name}: the recorded folder is neither the type's nor the root's"
                    );
                    folder
                };
                if copy.folder.is_nil() {
                    return (None, Some(REFUSE_NO_FOLDER.to_owned()));
                }
                (Some(copy), None)
            }
        }
    }

    fn assert_item(name: &str, recorded: &Recorded, copy: &GiveCopy, input: &Input) {
        assert!(recorded.id_generated, "{name}: the pin drew a new id");
        assert_ne!(copy.id, source_item(), "{name}: not the source's id");
        assert!(!copy.id.is_nil(), "{name}: not nil");
        assert_eq!(recorded.asset_id, copy.asset_id.to_string(), "{name}");
        assert_eq!(recorded.folder, copy.folder.to_string(), "{name}: folder");
        assert_eq!(recorded.owner, copy.owner.to_string(), "{name}: owner");
        assert_eq!(recorded.name, copy.name, "{name}: name");
        assert_eq!(
            recorded.description, copy.description,
            "{name}: description"
        );
        assert_eq!(recorded.asset_type, copy.asset_type, "{name}: asset type");
        assert_eq!(recorded.inv_type, copy.inv_type, "{name}: inv type");
        assert_eq!(recorded.creator_id, copy.creator_id, "{name}: creator");
        assert_eq!(
            recorded.creator_data, copy.creator_data,
            "{name}: creator data"
        );
        assert_eq!(
            recorded.current_permissions, copy.current_permissions,
            "{name}: the owner mask"
        );
        assert_eq!(
            recorded.base_permissions, copy.base_permissions,
            "{name}: the base mask"
        );
        assert_eq!(
            recorded.next_permissions, copy.next_permissions,
            "{name}: the next-owner mask"
        );
        assert_eq!(
            recorded.every_one_permissions, copy.everyone_permissions,
            "{name}: the everyone mask"
        );
        assert_eq!(
            recorded.group_permissions, copy.group_permissions,
            "{name}: the group mask"
        );
        assert_eq!(recorded.flags, copy.flags, "{name}: the flags");
        assert_eq!(
            recorded.group_id,
            copy.group_id.to_string(),
            "{name}: group"
        );
        assert_eq!(
            recorded.group_owned, copy.group_owned,
            "{name}: group owned"
        );
        assert_eq!(recorded.sale_type, copy.sale_type, "{name}: sale type");
        assert_eq!(recorded.sale_price, copy.sale_price, "{name}: sale price");
        // The stamp is the worker's, and the source carries no date at all:
        // those two flags are what the recording says about it.
        assert!(
            recorded.creation_date_is_now,
            "{name}: the copy is stamped when it is built"
        );
        assert!(
            !recorded.creation_date_from_source,
            "{name}: not the source's date"
        );
        assert_eq!(
            recorded.experience_id,
            Uuid::nil().to_string(),
            "{name}: no experience on a stock region"
        );
        // The source's own sale fields never reach the copy (1424-1427).
        assert_eq!(copy.sale_price, 0, "{name}: the sale is cleared");
        assert_eq!(copy.sale_type, 0, "{name}: the sale type is cleared");
        let _ = (input.sale_price, input.sale_type);
    }

    /// `drawn_id` separates the two recordings. The give's copy id is a
    /// `UUID.Random()` the oracle cannot record, so `Placehold`
    /// (`tools/give-oracle/Program.cs` 1501-1513, which replaces only the ids
    /// in `rig.Added`) strips it to `«id»` and this asserts Ferroan's own drawn
    /// id into the token. A move's read-back carries the id the packet named, so
    /// the oracle recorded it literally and the byte-for-byte comparison below
    /// covers the id instead of canonicalising it away.
    fn assert_element(
        name: &str,
        recorded: &str,
        copy: &GiveCopy,
        recipient: Uuid,
        drawn_id: bool,
    ) {
        let transaction = Uuid::from_u128(0x725);
        // The bulk mask, not the create-update one: `tokenise` below asserts
        // the element carries this value, and the recording strips the
        // element's own CRC to `«crc»` (`tools/give-oracle/Program.cs`
        // 602-603), so this is the only place the element's CRC is checked.
        let crc = crate::create_update::inventory_crc(
            copy.inv_type as i8,
            copy.asset_type as i8,
            copy.asset_id,
            copy.group_id,
            copy.owner,
            creator_uuid(&copy.creator_id),
            copy.id,
            copy.folder,
            crate::create_update::BULK_FULL_MASK_PERMISSIONS,
        );
        // 2855-2859: the queue is handed the viewer's own agent id, which is
        // the recipient the copy was made for.
        let mut element = bulk_update_element(recipient, transaction, copy);
        if drawn_id {
            tokenise(&mut element, "ItemID", &copy.id.to_string(), ID);
        }
        tokenise(
            &mut element,
            "TransactionID",
            &transaction.to_string(),
            TRANSACTION,
        );
        tokenise(
            &mut element,
            "CreationDate",
            &copy.creation_date.to_string(),
            DATE,
        );
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        tokenise(
            &mut element,
            "CRC",
            &STANDARD.encode(crc.to_be_bytes()),
            CRC,
        );
        assert_eq!(
            element, recorded,
            "{name}: the bulk-update element, byte for byte"
        );
        // The tokens are the recording's own, so an element that carried the
        // wrong id, stamp or CRC would have failed the assertions above rather
        // than canonicalising into agreement.
        if drawn_id {
            assert!(element.contains(ID), "{name}: the copy's id");
        } else {
            assert!(
                element.contains(copy.id.to_string().as_str()),
                "{name}: the read-back's own id"
            );
            assert!(!element.contains(ID), "{name}: a move's id is not a token");
        }
        assert!(element.contains(CRC), "{name}: the CRC");
    }

    fn assert_removed(name: &str, expected: &Expected, input: &Input) {
        let source = GiveSource {
            asset_id: source_asset(),
            name: input.item_name.clone(),
            description: input.item_description.clone(),
            asset_type: input.item_type,
            inv_type: input.item_inv_type,
            current_permissions: input.item_current,
            next_permissions: input.item_next,
            everyone_permissions: input.item_everyone,
            base_permissions: input.item_base,
            group_permissions: input.item_group,
            flags: input.item_flags,
            creator_id: creator().to_string(),
            creator_data: String::new(),
            owner: sender(),
            experience_id: Uuid::nil(),
        };
        let removed = removes_source(&source, input.bypass);
        if removed {
            assert_eq!(
                expected.deleted,
                vec![format!("{}:{}", sender(), source_item())],
                "{name}: the no-copy source is removed by the sender"
            );
        } else {
            assert!(
                expected.deleted.is_empty(),
                "{name}: the source is kept, as the recording says"
            );
        }
        // The removal is the last service call, before the bulk update.
        let calls = &expected.calls;
        if removed {
            let delete = calls
                .iter()
                .position(|call| call == "deleteItems")
                .unwrap_or_else(|| panic!("{name}: no delete was recorded"));
            let add = calls
                .iter()
                .position(|call| call == "addItem")
                .unwrap_or_else(|| panic!("{name}: no add was recorded"));
            let bulk = calls
                .iter()
                .position(|call| call == "bulkUpdate")
                .unwrap_or_else(|| panic!("{name}: no bulk update was recorded"));
            assert!(
                add < delete && delete < bulk,
                "{name}: add, then delete, then bulk"
            );
        }
    }

    /// Q626: one recorded folder give. `plan_offer` has already planned the
    /// bucket; this checks the folder and id set against the bucket's shape, a
    /// refusal against the alert and the empty recording the pin left, and — for
    /// a give that reached the walk — rebuilds the tree from the recorded copies
    /// and reproduces every packet the pin recorded, byte for byte, as the IAR
    /// replay does for its own walk. The call order and the per-item refusals
    /// `give_folder_service` makes are the give drive's tests, not this one: the
    /// replay runs the pure functions, not the service walk.
    fn folder_case(
        input: &Input,
        expected: &Expected,
        folder: &FolderOffer,
        recipient: Uuid,
        name: &str,
    ) {
        // 187-195: the id set the bucket built. A zero folder id never reaches
        // here — plan_offer answers ZeroFolder for it — so the folder is the
        // sender's, and the set holds it plus the two top items a multi-id
        // bucket names. A single-id or trailing-partial bucket names neither.
        assert_eq!(
            folder.folder_id,
            given_folder(),
            "{name}: the bucket names the sender's folder"
        );
        let mut want_ids = BTreeSet::from([given_folder()]);
        if !input.single_id_bucket && !input.trailing_partial_bucket {
            want_ids.insert(folder_item_a());
            want_ids.insert(folder_item_b());
        }
        assert_eq!(
            folder.ids.iter().copied().collect::<BTreeSet<_>>(),
            want_ids,
            "{name}: the id set the 190-195 loop built"
        );

        // A refusal: a folder the service does not have, a system folder type,
        // or no root for the recipient. Each is the module's alert (204), and
        // the recording stores no copy, walks nothing and sends no message.
        let refused = input.missing_folder
            || input.no_recipient_root
            || denied_give_folder_type(input.folder_type);
        if refused {
            assert_eq!(
                expected.agent_alerts,
                vec![REFUSE_NO_FOLDER_GIVE.to_owned()],
                "{name}: the refusal is the module's alert"
            );
            assert!(
                expected.folders.is_empty() && expected.folder_items.is_empty(),
                "{name}: a refusal stores no copy"
            );
            assert!(
                expected.bulk_folder.is_none(),
                "{name}: a refusal walks nothing"
            );
            assert!(
                expected.recipient_messages.is_empty() && expected.transferred.is_empty(),
                "{name}: a refusal sends no message"
            );
            return;
        }

        // A give that completed. The top copy is the one whose parent is the
        // recipient's root — the folder the module sent to the walk (211) and
        // named in the message (250-252).
        let top = expected
            .folders
            .iter()
            .find(|f| f.parent == root_folder())
            .unwrap_or_else(|| panic!("{name}: the recording has no root-parented folder copy"));

        // The recording matches the tree the case described: the copy keeps the
        // sender's name and version (1559), a child that was not refused is
        // copied under the top (1481-1485 skip a refused one), and a refused
        // item's alert (1578) is the only agent alert a completed give makes.
        assert_eq!(
            top.name, input.folder_name,
            "{name}: the copy keeps the sender's folder name"
        );
        assert_eq!(
            top.version, input.folder_version,
            "{name}: the copy keeps the sender's folder version"
        );
        assert_eq!(
            expected.folders.iter().any(|f| f.parent == top.id),
            input.folder_child && !input.child_denied_type,
            "{name}: a child that was not refused is copied under the top"
        );
        // The only agent alert a completed give makes is a refused item's
        // (1578), and the comparison is against the constant the way the
        // refusal branch above compares the module's: the recording carries
        // the pin's own `GiveInventoryItem` reason, so a folder path that
        // wrapped or reworded it fails here rather than passing on emptiness.
        let completed_alerts: Vec<String> = if input.top_item_no_transfer {
            vec![REFUSE_TRANSFER.to_owned()]
        } else {
            Vec::new()
        };
        assert_eq!(
            expected.agent_alerts, completed_alerts,
            "{name}: a completed give alerts a refused item's pin text and nothing else"
        );

        // 211-214: the walk, reproduced. The tree is every recorded folder's
        // contents — items in the order the give stored them, subfolders in
        // theirs — served one read per folder as `folder_packets` consumes them.
        if let Some(recorded) = expected.bulk_folder.as_deref() {
            let mut contents: HashMap<Uuid, FolderContents> = HashMap::new();
            for f in &expected.folders {
                contents.insert(
                    f.id,
                    FolderContents {
                        items: expected
                            .folder_items
                            .iter()
                            .filter(|it| it.folder == f.id)
                            .map(folder_item_to_push)
                            .collect(),
                        folders: expected
                            .folders
                            .iter()
                            .filter(|c| c.parent == f.id)
                            .map(folder_to_push)
                            .collect(),
                    },
                );
            }
            let root = PushFolder {
                id: top.id,
                parent: top.parent,
                type_: top.type_code as i8,
                name: top.name.clone(),
            };
            let transaction = recorded
                .first()
                .expect("the walk recorded a packet")
                .transaction;
            let packets =
                folder_packets(recipient, &root, &mut RecordedTree(contents), transaction);
            assert_eq!(
                packets.len(),
                recorded.len(),
                "{name}: the walk sent a different number of packets than the pin recorded"
            );
            for (index, (got, row)) in packets.iter().zip(recorded).enumerate() {
                assert_walk_packet(name, index, row, got);
            }
        } else {
            // 254: the recipient outside the region is not walked, but the give
            // still stored the copies (200 ran before the presence was read).
            assert!(
                !expected.folders.is_empty() && !expected.folder_items.is_empty(),
                "{name}: an absent recipient still gets the copies stored"
            );
        }

        // 250-257: the message names the new folder. A recipient in the region
        // is sent to directly; one outside it is handed to the transfer module.
        let bucket = [vec![8u8], top.id.as_bytes().to_vec()].concat();
        if input.present {
            assert!(
                expected.transferred.is_empty(),
                "{name}: a recipient in the region is not handed to the transfer module"
            );
            assert_eq!(
                expected.recipient_messages.len(),
                1,
                "{name}: one message to the recipient"
            );
            let msg = &expected.recipient_messages[0];
            assert_eq!(
                msg.binary_bucket,
                upper_hex(&bucket),
                "{name}: 250-252 — the asset type back and the new folder's id"
            );
            assert_eq!(msg.bucket_length, bucket.len(), "{name}: the bucket length");
            assert_eq!(
                msg.session_id,
                top.id.to_string(),
                "{name}: 208-209 — the session names the new folder"
            );
        } else {
            assert!(
                expected.recipient_messages.is_empty(),
                "{name}: an absent recipient is not sent to directly"
            );
            assert_eq!(
                expected.transferred.len(),
                1,
                "{name}: the transfer module carries the message"
            );
        }
    }

    /// One recorded walk packet against the packet `folder_packets` built: the
    /// recorded bytes decode to exactly that packet, and the Rust encoder
    /// reproduces the recorded body. The same two-way comparison the IAR replay
    /// makes, so a drifted block, mapping or byte order fails here.
    fn assert_walk_packet(
        name: &str,
        index: usize,
        row: &RecordedPacket,
        got: &BulkUpdateInventory,
    ) {
        let context = format!("{name}: packet {index}");
        assert_eq!(
            row.agent, got.agent_data.agent_id,
            "{context}: the agent differs"
        );
        assert_eq!(
            row.transaction, got.agent_data.transaction_id,
            "{context}: the transaction differs"
        );
        let wire = base64::engine::general_purpose::STANDARD
            .decode(&row.b64)
            .unwrap_or_else(|error| panic!("{context}: the bytes are not base64: {error}"));
        // The recorded bytes are OpenMetaverse's `ToBytes`: a six-byte packet
        // header, the message number, and the raw body. `ToBytes` does not code
        // the body, so the body is read directly instead of through
        // `parse_packet`, which would zero-decode it on the header's marker bit.
        let mut number = Vec::new();
        BulkUpdateInventory::ID.encode(&mut number);
        assert!(
            wire.len() > 6 + number.len(),
            "{context}: the recorded bytes are too short for a packet"
        );
        assert_eq!(
            &wire[6..6 + number.len()],
            number.as_slice(),
            "{context}: the recorded bytes do not carry the message number after the header"
        );
        let body = &wire[6 + number.len()..];
        let decoded = BulkUpdateInventory::decode(body)
            .unwrap_or_else(|error| panic!("{context}: the recorded bytes do not decode: {error}"));
        assert_eq!(
            &decoded, got,
            "{context}: the fields differ from the recorded bytes"
        );
        let mut writer = Writer::new();
        got.encode_body(&mut writer);
        assert_eq!(
            writer.buf, body,
            "{context}: the Rust encoder does not reproduce the recorded body"
        );
    }

    /// The recorded copies behind the walk, served one read per folder as
    /// `folder_packets` consumes them, exactly as the give worker's `CopyTree`
    /// serves the collections it pre-read.
    struct RecordedTree(HashMap<Uuid, FolderContents>);

    impl IarFolderContents for RecordedTree {
        fn folder_content(&mut self, _agent: Uuid, folder: Uuid) -> FolderContents {
            self.0.remove(&folder).unwrap_or_default()
        }
    }

    fn folder_to_push(folder: &RecordedFolder) -> PushFolder {
        PushFolder {
            id: folder.id,
            parent: folder.parent,
            type_: folder.type_code as i8,
            name: folder.name.clone(),
        }
    }

    fn folder_item_to_push(item: &RecordedFolderItem) -> PushItem {
        PushItem {
            item_id: item.item_id,
            asset_id: item.asset_id,
            folder: item.folder,
            creator_id: item.creator_id,
            owner_id: item.owner,
            group_id: item.group_id,
            group_owned: item.group_owned,
            base_mask: item.base_mask,
            owner_mask: item.owner_mask,
            group_mask: item.group_mask,
            everyone_mask: item.everyone_mask,
            next_owner_mask: item.next_mask,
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

    fn assert_message(
        name: &str,
        expected: &Expected,
        copy: &GiveCopy,
        input: &Input,
        recipient: Uuid,
    ) {
        let built = bucket(input);
        // 251: the byte the frame reads where `plan_offer` admitted the bucket.
        // This case reached here as `Offer::Item`, so the bucket is long enough.
        assert!(
            built.len() >= BUCKET_REWRITTEN,
            "{name}: the bucket carries the byte the rewritten one reads"
        );
        let asset_type = built[0];
        let offer = InventoryOffer {
            sender: sender(),
            recipient,
            from_name: "Fixture Sender".to_owned(),
            message: "here you go".to_owned(),
            position: [120.0, 130.0, 25.0],
            from_group: false,
        };
        let job = GiveJob {
            asset_type,
            offer,
            target: GiveTarget::Item(source_item()),
            timestamp: 1_700_000_456,
        };
        let message = instant_message(&job, copy.id, pinned("000000000060"), 4242);
        let recorded = if input.present {
            assert!(
                expected.transferred.is_empty(),
                "{name}: a recipient in the region is not handed to the transfer module"
            );
            assert_eq!(expected.recipient_messages.len(), 1, "{name}: one message");
            &expected.recipient_messages[0]
        } else {
            assert!(
                expected.recipient_messages.is_empty(),
                "{name}: an absent recipient is not sent to directly"
            );
            assert_eq!(expected.transferred.len(), 1, "{name}: one transferred");
            assert!(
                !expected.calls.iter().any(|call| call == "bulkUpdate"),
                "{name}: no bulk update for an absent recipient"
            );
            &expected.transferred[0]
        };
        assert_eq!(recorded.from_agent_id, sender().to_string(), "{name}: from");
        assert_eq!(
            recorded.from_agent_name, job.offer.from_name,
            "{name}: name"
        );
        assert_eq!(
            recorded.to_agent_id,
            job.offer.recipient.to_string(),
            "{name}: to"
        );
        assert_eq!(
            recorded.dialog, DIALOG_INVENTORY_OFFERED,
            "{name}: the dialog is carried through"
        );
        assert_eq!(recorded.from_group, job.offer.from_group, "{name}: group");
        assert_eq!(recorded.message, job.offer.message, "{name}: message");
        assert_eq!(
            recorded.session_id, ID,
            "{name}: the session id is the token"
        );
        assert_eq!(
            message.message_block.id, copy.id,
            "{name}: the session id names the copy"
        );
        // 256 and 262: the module writes 0 in both branches.
        assert_eq!(recorded.offline, 0, "{name}: offline");
        assert_eq!(message.message_block.offline, 0, "{name}: offline");
        assert_eq!(recorded.position, job.offer.position, "{name}: position");
        assert_eq!(
            recorded.parent_estate_id, 4242,
            "{name}: the estate id the pin's scene carried"
        );
        assert_eq!(message.message_block.parent_estate_id, 4242, "{name}");
        assert_eq!(
            recorded.region_id,
            pinned("000000000060").to_string(),
            "{name}"
        );
        assert_eq!(
            message.message_block.region_id,
            pinned("000000000060"),
            "{name}: the region id"
        );
        assert!(recorded.timestamp_set, "{name}: the stamp is set");
        assert_eq!(message.message_block.timestamp, 1_700_000_456, "{name}");
        // 250-252: the rewritten bucket, the asset type byte and the copy id.
        assert_eq!(recorded.bucket_length, BUCKET_REWRITTEN, "{name}: length");
        assert_eq!(message.message_block.binary_bucket.len(), BUCKET_REWRITTEN);
        assert_eq!(
            recorded.binary_bucket,
            format!("06{ID_HEX}"),
            "{name}: token"
        );
        let built = message.message_block.binary_bucket.clone();
        assert_eq!(built[0], input.bucket_type, "{name}: the asset type byte");
        assert_eq!(
            Uuid::from_bytes(built[1..].try_into().expect("sixteen bytes")),
            copy.id,
            "{name}: the bucket names the copy"
        );
        assert_eq!(
            upper_hex(&built),
            recorded
                .binary_bucket
                .replace(ID_HEX, &upper_hex(copy.id.as_bytes())),
            "{name}: the bucket's bytes"
        );
        // Q666: the off-region branch hands the region's transfer module an
        // `OutboundMessage`, and [`off_region_message`] is the builder the frame
        // calls. Comparing it against the recording witnesses the hand-off
        // itself and not only the viewer packet built beside it: 243 and 209 put
        // the copy's id in the session, 250-252 rewrite the bucket, 256 and 262
        // write `offline` 0, and the estate and region ids are the pin's scene's
        // own — `GridInstantMessage.cs` 97-99 fills both from the scene the rig
        // handed the constructor, the rig records both back (`Program.cs`
        // 1262-1263), and so each is compared against `recorded` and not against
        // the literal the call below hands the builder. The two branches send the
        // same fields, so a builder that dropped one would still pass the
        // comparisons above and fail here.
        if !input.present {
            let handoff = off_region_message(&job, copy.id, pinned("000000000060"), 4242);
            assert_eq!(handoff.from_agent_id, sender(), "{name}: from");
            assert_eq!(
                handoff.from_agent_name, recorded.from_agent_name,
                "{name}: name"
            );
            assert_eq!(handoff.to_agent_id, recipient, "{name}: to");
            assert_eq!(
                handoff.dialog, DIALOG_INVENTORY_OFFERED,
                "{name}: the dialog"
            );
            assert_eq!(handoff.from_group, recorded.from_group, "{name}: group");
            assert_eq!(handoff.message, recorded.message, "{name}: message");
            assert_eq!(
                handoff.im_session_id, copy.id,
                "{name}: 243 and 209 — the session names the copy"
            );
            assert_eq!(handoff.offline, 0, "{name}: 256 and 262");
            assert_eq!(handoff.position, job.offer.position, "{name}: position");
            assert_eq!(
                handoff.parent_estate_id, recorded.parent_estate_id,
                "{name}: the estate id"
            );
            assert_eq!(
                handoff.region_id.to_string(),
                recorded.region_id,
                "{name}: the region id the pin's scene carried"
            );
            assert_eq!(
                handoff.binary_bucket.len(),
                BUCKET_REWRITTEN,
                "{name}: the bucket length"
            );
            assert_eq!(handoff.binary_bucket[0], asset_type, "{name}: 251");
            assert_eq!(
                Uuid::from_bytes(
                    handoff.binary_bucket[1..]
                        .try_into()
                        .expect("sixteen bytes at offset one")
                ),
                copy.id,
                "{name}: 252 — the bucket names the copy"
            );
        }
    }
}
