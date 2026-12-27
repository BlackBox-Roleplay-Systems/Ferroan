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

/// Attachment copies the frame has admitted and whose inventory insert the
/// region's copy worker has not reported back yet, each with the item delete
/// held for it (Q571g).
///
/// One entry is one `FromItemID` the frame drew for a worn attachment before its
/// copy rode the take queue, holding the agent whose `ObjectDrop` delete waits
/// for that insert, or none while no drop has arrived. The pin has no window to
/// bound: `AddSceneObjectAsNewAttachmentInInv` copies synchronously and inserts
/// the item (`InventoryAccessModule.cs` 631 at Pin10 `7dbaf74dd6`) before it
/// publishes the id at `AttachmentsModule.cs` 1205, so the drop's
/// `InventoryService.DeleteItems` at 891 can never reach the service ahead of
/// its own item's insert. Ferroan's copy rides the take worker (D6) and the two
/// queues have independent consumers, so the frame holds the delete instead of
/// posting it and the copy worker's own `UpdateCreateInventoryItem` reply
/// releases it; that hold is what keeps the pin's per-item order across the
/// hand-off, and the registry is what it costs.
///
/// This bound reports as `region.attachment-copy-deletes`
/// (docs/limits/region.attachment-copy-deletes.md). Attach and drop traffic
/// fills it — one entry per attachment whose copy has not landed, each leaving
/// one inventory round trip after the copy — so its depth is decided from
/// outside, and the figure is the delete queue's own: a held delete stands in
/// for the slot on that queue it has not been posted to yet, so the two are
/// bounded alike, and the reservation is taken before the job rides, so an
/// admitted copy always has its hold and the two ends cannot disagree. An entry
/// past the bound is not recorded and its copy is not admitted either: the take
/// is refused with the agent named in the readout, no job rides, the object
/// stays in the world as `region.take-jobs`'s full queue leaves it and the
/// wear's seat at `AttachmentsModule.cs` 728 still lands, so the group wears
/// without an inventory item and without an appearance row — which is the pin's
/// temp-attach shape, and what the refusal costs is the row and not the object.
/// Both send-failure arms of the enqueue take their reservation back, so no
/// entry stands for an insert that is not coming. Neither of the two arms that
/// are not this bound loses anything and neither reports: a reply for an id no
/// entry holds found no delete waiting on it, and a reply the stopped frame
/// refuses takes the registry with the scene it belongs to.
pub const ATTACHMENT_COPY_DELETES: usize = 64;
