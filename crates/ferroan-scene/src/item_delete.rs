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
/// This bound reports as `region.item-delete-jobs`
/// (docs/limits/region.item-delete-jobs.md). A viewer's `ObjectDrop` fills the
/// queue, one job per detach the wearer asked for, so its depth is decided from
/// outside and the job past it is dropped and reported with the agent whose
/// delete was lost. The two arms that are not this bound — the scene holds no
/// delete channel at all, and a channel whose receiver the region took and
/// dropped without spawning a worker, the case when the inventory service URI is
/// missing — drop the job with their own `tracing::warn!` carrying the item and
/// the reason, as `region.appearance-saves` and `region.take-jobs` do for the
/// same two arms of their queues.
///
/// Q571d's row gives the attachments module's appearance save queue no id and
/// names `region.attachments` (P2.13c) and `region.cross-attachments` (P2.13f)
/// as the only new ids that module adds. That sentence is about the save queue,
/// whose key space is the region's root agents and whose depth `region.root-agents`
/// already bounds; the row never mentions this queue. AGENTS.md §6 asks for a
/// stable id on every bound outside input reaches, and a viewer's `ObjectDrop`
/// reaches this one, so this round adds the third id and records the departure
/// from the row's sentence in docs/found/Q571d.md for the manager.
pub const ITEM_DELETE_JOBS: usize = 64;
