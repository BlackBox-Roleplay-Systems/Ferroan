// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The inventory item delete job (Q571d, P2.13d): new Ferroan code, the shape
//! [`crate::set_appearance::AppearanceSave`] (Q52) and
//! [`crate::take::TakeJob`] (Q448) carry.
//!
//! `AttachmentsModule.DetachSingleAttachmentToGround` ends its locked tail
//! with `m_scene.InventoryService.DeleteItems(sp.UUID, uuids)`
//! (`Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! 891 at Pin10 `7dbaf74dd6`): the inventory item the worn object came from
//! leaves the agent's inventory with the object. The pin's call is synchronous
//! into the service connector on the module's own thread; Ferroan's frame
//! thread does not block on HTTP (D6), so the job is this struct and the
//! region's worker is what runs it —
//! `crates/ferroan-region/src/item_delete.rs` — through the region's
//! inventory client, whose `delete_items` the service store has served since
//! Q73.

use uuid::Uuid;

/// One `DeleteItems` call as the ground detach makes it: the agent whose
/// inventory the items leave, and the item ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDelete {
    /// `sp.UUID`, the call's first argument — the wearing agent, not the
    /// object's owner.
    pub agent: Uuid,
    /// The call's `List<UUID>`. The ground detach posts one id, the group's
    /// `FromItemID`; the list is the pin's own argument shape and the
    /// inventory form's temp branch (932–950) posts one too.
    pub items: Vec<Uuid>,
}

/// Delete jobs the frame has accepted and the region's delete worker has not
/// taken. One job is one agent's list, and one detach posts one.
///
/// The row names no limit id for this queue and says the attachments module
/// adds no new one (`TASKS.md` P2.13d: "`region.attachments` (P2.13c) and
/// `region.cross-attachments` (P2.13f) are therefore the only new ids this
/// module adds"), while deciding the two drops it does name — the close flush
/// with no presence and a save still pending when the region stops — as
/// logged losses rather than limit refusals. A full or closed queue therefore
/// reports as a `tracing::warn!` carrying the agent id and the reason, the
/// shape the row gives both drops, and the row's report block asks the
/// manager whether this queue wants an id of its own (docs/found/Q571d.md).
pub const ITEM_DELETE_JOBS: usize = 64;
