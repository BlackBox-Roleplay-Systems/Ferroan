// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q941: `Scene.ChangePlacement`'s three viewer messages, written on the frame
//! thread (P5.120).
//!
//! `Scene.AddInventoryItem`'s fallback (`Scene.Inventory.cs` 614-672) puts an
//! item the service refused into a folder of its own choosing, and when the
//! folder the packet named was not zero it tells the viewer where the item went
//! before the caller's own reply: 661 calls `ChangePlacement` (674-688), which
//! reads the parent (680), sends the removal (681), the bulk update (682) and the
//! alert naming both folders (686). Ferroan logged that line instead of sending
//! any of the three. [`crate::placement`] carries the two elements and the
//! text; this module is where the frame writes them.
//!
//! The three are one delivery and the order is the pin's. 681 and 682 end in
//! `eq.Enqueue(...)` (`LLClientView.cs` 13586, 13699) and so ride the agent's
//! event queue through the region-installed sink, while 686's
//! `SendAgentAlertMessage` ends in `OutPacket` (12970) and rides the client's own
//! connection. [`Scene::emit_event`] is the first and
//! [`ViewerFeed::send_avatar_packet`] the second, and [`Scene::write_placement`]
//! calls them in 681, 682, 686 order from one value, so no reader can see the
//! alert before the two elements that name the same folder.
//!
//! The recipient is the item owner's own seated viewer and the session is that
//! viewer's own session, which is what 676-679 and 13574 say and is **not** the
//! circuit Q912 FIX 6 captures. FIX 6 is about the reply: 1777's
//! `UpdateCreateInventoryItem` takes `remoteClient` and never re-resolves it, so
//! the create arm of [`crate::inventory_ops::OpDelivery`] sends on
//! `OpAnswer::circuit`. `ChangePlacement` is not a reply and does not take
//! `remoteClient` — it reads `GetScenePresence(item.Owner)` (676) and saves
//! `sp.ControllingClient` (679) **before** 680's service call, and the client it
//! saved is the one 681-686 write on. So the posting worker resolves the seat
//! through [`TerrainFrame::placement_seat`] before it makes 680's read, in the
//! pin's order, and [`crate::placement::PlacementNotice`] carries the
//! [`ViewerFeed`] `Arc` to the frame, which writes on the seat the notice holds.
//! Resolving at delivery instead — reading [`Scene::viewers`] when the element
//! is written — would let a reconnection during the read move the seat, and
//! 13574's `SessionId` would name the replacement's session rather than the one
//! the saved client holds. An agent with no seated viewer gets nothing, which is
//! 677's `sp is not null` and its `IsActive`, and the gate closes **before**
//! 680, so a closed gate reads no parent either.
//!
//! The session reaches the feed at attach: [`TerrainFrame::new_feed_for`] is the
//! only production builder of a viewer's feed and
//! `circuit_dispatch.rs`'s attach site hands it the circuit's `session_id`, so
//! the value 13574 writes is the session of the connection that held the item
//! owner when [`TerrainFrame::placement_seat`] resolved the seat.
//!
//! `frame.rs` carries this `mod` line, the [`Request::InventoryPlacement`] and
//! [`Request::PlacementSeat`] declarations and their dispatch arms, and nothing
//! else of this feature. The region reaches the trio through
//! [`crate::inventory_ops::OpDelivery::Placement`] on Q912's jobs and through
//! [`TerrainFrame::inventory_placement`] on the take's own path, and both post
//! ahead of the same add's create reply so the frame writes the three before
//! packet 267 as 661 does.

use super::*;

impl TerrainFrame {
    /// The door for one fallback's three messages from a caller that holds no
    /// place on the region's job queue and no captured circuit of its own: the
    /// take's copy (`take_drive.rs`'s `AddInventoryItem` caller) and any other
    /// path that reaches the shared add outside Q912's three edits.
    ///
    /// A frame that has stopped refuses the post and the caller's own reply
    /// rides regardless, as C# does — 661's throw is the only way the reply is
    /// lost, and [`TerrainFrame::request`] has already said why.
    pub fn inventory_placement(
        &self,
        notice: crate::placement::PlacementNotice,
    ) -> Result<(), TerrainError> {
        self.request(Request::InventoryPlacement { notice })
    }

    /// 676-679's seat read, to run **before** the caller makes 680's parent
    /// read: the item owner's own [`ViewerFeed`], `Arc`-cloned off
    /// [`Scene::viewers`], which is this thread's state and which the region's
    /// workers cannot read (D39).
    ///
    /// `None` is 677's gate closed — no presence, or one that is not active —
    /// and the pin's `ChangePlacement` returns there: a caller holding a `None`
    /// makes no 680 read and posts no trio, as the pin's `return` says. The
    /// `Arc` keeps the seat in the caller's hands even when a later attach of
    /// the same agent replaces the frame's entry, which is the whole of why the
    /// trio writes on the seat 679 saved and not on a replacement (Q941 FIX 3).
    pub fn placement_seat(
        &self,
        owner: Uuid,
    ) -> Result<Pending<Option<Arc<ViewerFeed>>>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::PlacementSeat { owner, reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// [`Request::InventoryPlacement`]'s arm: [`Self::write_placement`] on the
    /// seat the notice carries, resolved by [`TerrainFrame::placement_seat`]
    /// **before** 680's read and not here at delivery.
    pub(super) fn deliver_placement(&self, notice: crate::placement::PlacementNotice) {
        // The item owner and not the agent who raised the packet, which for a
        // take is the deleter and for a god deleting another's object is
        // neither: 676 reads the owner's presence, and the seat it resolved is
        // the one on `notice`.
        self.write_placement(notice.item.owner_id, &notice.seat, &notice);
    }

    /// 681, 682 and 686 for `to`, on `feed`, in the pin's order.
    ///
    /// `feed` is the presence's own `ControllingClient` (679), carried on the
    /// notice as [`PlacementNotice::seat`](crate::placement::PlacementNotice::seat)
    /// and resolved before 680's read — 676-679 run before 680 in the pin — so
    /// its [`ViewerFeed::session`](crate::terse::ViewerFeed::session) is the
    /// `SessionId` 13574 writes into the removal beside the agent id: the
    /// session of the seat that held the owner when the trio was built, which a
    /// reconnection landing during the read cannot move.
    ///
    /// 682's transaction is 13632's `UUID.Random()`, drawn per element, so it is
    /// drawn here and not carried by the item — the same reason the `Bulk` arm of
    /// `deliver_op_answer` draws one.
    pub(super) fn write_placement(
        &self,
        to: Uuid,
        feed: &ViewerFeed,
        notice: &crate::placement::PlacementNotice,
    ) {
        // 681: `cli.SendRemoveInventoryItems([item.ID])`, one id, so 13578's loop
        // runs once and the element carries one map.
        let removal = notice.remove_element(to, feed.session());
        self.emit_event(
            to,
            removal.as_bytes(),
            "the viewer is not told the item left the folder it was added to",
        );
        // 682: `cli.SendBulkUpdateInventory(Array.Empty<InventoryFolderBase>(),
        // [item])`, the two-array overload at 13618 and not the single-node form
        // at 2843.
        let bulk = notice.bulk_element(to, Uuid::new_v4());
        self.emit_event(
            to,
            bulk.as_bytes(),
            "the viewer is not told the item's folder changed",
        );
        // 686: `cli.SendAgentAlertMessage(message, false)`. The packet's own
        // leading slash is the encoder's, as it is for every alert, and the
        // 255-byte cut of the field is the encoder's too and not of the text.
        feed.send_avatar_packet(AvatarPacket::AgentAlertModal(notice.alert(), false));
    }
}
