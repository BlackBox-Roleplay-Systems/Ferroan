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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The worn attachment's inventory save job (Q571h, P2.13f1): the shape
//! [`crate::item_delete::ItemDelete`] (Q571d) and [`crate::take::TakeJob`]
//! (Q448) carry, and the permission fold the pin's own serializer-side write
//! computes.
//!
//! `AttachmentsModule.UpdateDetachedObject`
//! (`Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! 1242–1277 at Pin10 `7dbaf74dd6`) removes the worn group from the scene and
//! then, when the wearer is a local user, rewrites the item the group came
//! from so the attachment survives the logout: `UpdateKnownItem` (1028)
//! serializes the group, stores a new asset for it, repoints the item at that
//! asset and writes the item back through
//! `InventoryAccessModule.UpdateInventoryItemAsset`
//! (`Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs`
//! 422–440). Every one of those writes is a service call on the pin's own
//! module thread; Ferroan's frame thread does not block on HTTP (D6), so the
//! frame thread takes the snapshot, applies the un-attach writes to it and
//! hands the job over, and the region's worker runs the writes —
//! `crates/ferroan-region/src/attachment_save.rs`.

use ferroan_types::{
    PERM_COPY, PERM_EXPORT, PERM_FOLDED_MASK, PERM_MODIFY, PERM_MOVE, PERM_TRANSFER,
};

use crate::ObjectGroup;
use crate::take::current_and_folded_next_permissions;
use uuid::Uuid;

/// One `UpdateKnownItem` save as the inventory detach makes it: the wearer
/// whose inventory the item is, the item the group came from, and the group
/// after the un-attach writes the frame applied to its snapshot.
#[derive(Clone, Debug)]
pub struct AttachmentSave {
    /// `sp.UUID`, the call's principal. `UpdateKnownItem` reads the item back
    /// under it (1058) and refuses it when the stored owner is another agent
    /// (1061–1065), so the worker needs the wearer and not the region.
    pub agent: Uuid,
    /// `grp.FromItemID` (1045), read before the group left the scene. A temp
    /// attachment's is zero and the frame does not post a job for one; the
    /// field is carried because the pin's own `GetItem` names it.
    pub item: Uuid,
    /// The group's snapshot with `UpdateDetachedObject`'s writes already on
    /// it: the root's parent word back to 0 (1262) and every part's group
    /// position set to the root's attached position (1269). The pin serializes
    /// the group *after* `DeleteSceneObject` (1257) and those two writes, so
    /// the asset the worker stores carries them; Ferroan must take the
    /// snapshot before `remove_group` retires the runtime maps the snapshot
    /// reads, which is why the writes land on the snapshot rather than on the
    /// scene.
    pub group: ObjectGroup,
}

/// Attachment-save jobs the frame has accepted and the region's save worker
/// has not taken. One job is one worn attachment leaving the scene, and a
/// logout derez posts one per attachment the wearer has on
/// (`AttachmentsModule.DeRezAttachments` 546–574, whose loop is 562–571).
///
/// This bound reports as `region.attachment-save-jobs`
/// (docs/limits/region.attachment-save-jobs.md). A wearer's logout fills the
/// queue — one job per attachment, up to
/// [`crate::attachments::MAX_AGENT_ATTACHMENTS`] per presence and one
/// presence per leaving agent — so its depth is decided from outside and the
/// job past it is dropped and reported with the agent whose save was lost.
/// The two arms that are not this bound — the scene holds no save channel at
/// all, and a channel whose receiver the region took and dropped without
/// spawning a worker, the case when the inventory service URI is missing —
/// drop the job with their own `tracing::warn!` carrying the item and the
/// reason, as `region.item-delete-jobs` and `region.take-jobs` do for the
/// same two arms of their queues.
///
/// Q571h's row names `region.attachments` (P2.13c) and
/// `region.cross-attachments` (P2.13f2) as the only ids the attachments
/// module adds. That sentence is about the wearer's attachment list and the
/// crossing bound, and Q571d already recorded the same departure for
/// `region.item-delete-jobs` (docs/found/Q571d.md); this queue is a third
/// bound outside input reaches, AGENTS.md §6 asks for an id on every one, and
/// the departure is recorded here and in docs/found/Q571h.md for the manager.
pub const ATTACHMENT_SAVE_JOBS: usize = 64;

/// `InventoryItemFlags.ObjectSlamPerm | ObjectOverwriteBase |
/// ObjectOverwriteOwner | ObjectOverwriteGroup | ObjectOverwriteEveryone |
/// ObjectOverwriteNextOwner` (1070–1072): the six option bits
/// `UpdateKnownItem` clears from the item's flags before it writes it back.
/// The five overwrite options are the five `buy.rs`'s private
/// `ITEM_OVERWRITE_MASK` sums and `inventory_transfer.rs`'s private
/// `OVERWRITE_FLAGS` sums, and both read them from the pin's own compiled enum
/// in `fixtures/give/cases.json`'s `enums.inventoryItemFlags` block
/// (65536 | 131072 | 262144 | 524288 | 1048576); the slam bit is
/// [`crate::take::ITEM_FLAG_SLAM_PERM`], 256. Bit 21,
/// `ObjectHasMultipleItems`, is not among the six and survives, as
/// docs/found/Q625.md records for the five-bit mask.
pub const ITEM_FLAGS_TO_CLEAR: u32 = 0x001f_0100;

/// The permission mask `UpdateKnownItem` works inside (1074–1076 and
/// 1085–1091): Copy, Transfer, Modify, Move, Export and the folded bits. The
/// same six [`crate::take::add_permissions`] starts from; neither this path
/// nor that one applies the no-mod fold or the fix-and-fold, which is what
/// separates it from the buy copy's [`crate::buy::copy_item_perms`].
const UPDATE_MASK: u32 =
    PERM_COPY | PERM_TRANSFER | PERM_MODIFY | PERM_MOVE | PERM_EXPORT | PERM_FOLDED_MASK;

/// The five permission words `UpdateKnownItem` writes onto the item
/// (1080–1084).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateKnownItemPerms {
    /// `item.BasePermissions = permsBase` (1080).
    pub base: u32,
    /// `item.CurrentPermissions = permsBase` (1081), then narrowed by
    /// `UPDATE_MASK` again at 1085–1091.
    pub current: u32,
    /// `item.NextPermissions = permsBase & grp.RootPart.NextOwnerMask |
    /// (uint)PermissionMask.Move` (1082).
    pub next: u32,
    /// `item.EveryOnePermissions = permsBase & grp.RootPart.EveryoneMask`
    /// (1083).
    pub everyone: u32,
    /// `item.GroupPermissions = permsBase & grp.RootPart.GroupMask` (1084).
    pub group: u32,
}

/// `UpdateKnownItem`'s permission fold (1074–1091) over the snapshot, or
/// `None` when the snapshot carries no root: `grp.RootPart` null has no
/// Ferroan answer, and the worker logs the job and writes nothing, as
/// `buy_drive.rs`'s copy branch does for a group with no root part.
///
/// `permsBase` is the six-bit mask narrowed by the group's current-and-folded
/// next permissions (1078), with Move forced on (1079); the four remaining
/// words are that base against the root's next-owner, everyone and group
/// masks (1082–1084). The pin reads `grp.CurrentAndFoldedNextPermissions()`,
/// which is [`current_and_folded_next_permissions`] with `parts[0]` the root,
/// and the three root masks the snapshot's root carries — the same reads
/// [`crate::buy::copy_item_perms`] makes.
///
/// The 1085–1091 re-clear is transcribed even though it cannot change the
/// answer: `current` is `permsBase`, and `permsBase` is already inside
/// `UPDATE_MASK` apart from the Move bit 1079 forces on, which the mask
/// carries. The pin's own trailing comment ("Preserve folded permissions ??")
/// marks it as the author's own doubt, and a fold that dropped it would read
/// as a transcription error rather than as an observation.
pub fn update_known_item_perms(group: &ObjectGroup) -> Option<UpdateKnownItemPerms> {
    let root = group.parts.first()?;
    let mut base = UPDATE_MASK & current_and_folded_next_permissions(&group.parts);
    base |= PERM_MOVE;
    Some(UpdateKnownItemPerms {
        base,
        current: base & UPDATE_MASK,
        next: base & root.next_owner_mask | PERM_MOVE,
        everyone: base & root.everyone_mask,
        group: base & root.group_mask,
    })
}
