// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The source file carries the grant this notice lists: the Halcyon and
// OpenSimulator contributor lines at LSLSystemAPI.cs 2-3 and the 2015
// BSD-3-Clause grant of 9-37 (the whole notice at 1-37); the Halcyon text
// is in licenses/Halcyon.txt, and NOTICE.md records the Phlox.ScriptEngine
// Apache-2.0 origin, licenses/Phlox.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 15440 and 21574-21612 — the
//     prim and item the ask takes, and the parent owner, group, root
//     creator and inventory-item reads the three-argument llTargetedEmail
//     makes, which PartFacts carries. The five resolved facts beside them
//     ride from the region's port of EmailModule.cs, which keeps that
//     source's notice in crates/ferroan-region/src/email.rs.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: the reads ride as owned fields of one answer per
// call over the frame's request channel, and the local-prim set's cap is
// Ferroan's own where the pin bounds nothing. The C# source is not copied.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The prim facts a service-lane email body asks the frame for (Q370).
//!
//! D240 gave the service-call lane one door per session over the region's
//! services and directed this row's send over the Q432c scene bridge. The
//! bridge cannot carry it: it is installed per drive on the script thread and
//! permits one call in flight per thread, and a `Defer` or `RunAsync` body runs
//! on a lane worker, which is neither. `docs/decisions/D-Q370-service-lane-prim-facts-request.md`
//! records the amendment and the route the maintainer chose: a part-facts
//! request on the Q460 pattern, the frame's own request channel carrying owned
//! data to a worker that must not hold the scene (D39).
//!
//! # The shape, and why it is a trait and not a door reach
//!
//! [`PartFactsAsk`] is one method and the frame implements it over its own
//! request channel, the way `Request::SimulatorFacts` is answered
//! (`crates/ferroan-scene/src/simulator_data.rs` 519-528). It is not a reach on
//! [`ServiceDoor`](crate::ServiceDoor): the door reaches the region's *services*
//! — the email module, its clock, the account lookup — and scene state stays on
//! the one route D240 chose, so a second door onto it would be "a second way to
//! reach the same state under different bounds", which is what D240 refused for
//! the scene bridge. The send itself stays a door reach beside `email_next`,
//! because the module is the region's service and not scene state.
//!
//! The answer is `Option` for the same reason Q460's is: `None` is the frame
//! gone — the send failed, or the frame dropped the reply when it stopped — and
//! every body here reads it as the pin's null guard, which is the pin's
//! missing-module return and not an error. A part the region does not hold is
//! **not** `None`: the pin's `findPrim` answers null and
//! `resolveNamePositionRegionName` returns false, and `SendEmail` returns after
//! its throttles (`EmailModule.cs` 316-360, 424-425), so the frame answers
//! `Some` with `present: false` and the module's own order produces the pin's
//! outcome.
//!
//! # The bound the facts need and the pin has none of
//!
//! Every fact but one is a fixed number of values. That one,
//! [`PartFacts::local`], is the region's whole prim population: the pin's
//! `IsLocal` walks `m_Scenes` per lookup and bounds nothing
//! (`EmailModule.cs` 316-327, 556). Ferroan copies it across a channel, so it
//! carries a cap of its own and reports on `email.local-prims` where the
//! population passes it.

use uuid::Uuid;

/// The prim facts one email body asks the frame for (Q370).
///
/// The five `SendRequest` takes as inputs — the prim's name, its position text,
/// the region's name, whether the prim is present in this instance and the set
/// of local prims (`crates/ferroan-region/src/email.rs` 187-206) — are the
/// strings and the set the pin resolves *inside* `EmailModule.SendEmail` from
/// `m_Scenes` (`findPrim`, `resolveNamePositionRegionName`, `IsLocal`,
/// `EmailModule.cs` 316-360), and the last four are what the three-argument
/// `llTargetedEmail` reads off `m_host` and its parent before it sends
/// (`LSLSystemAPI.cs` 21587, 21593-21594 at Pin10 `7dbaf74dd6`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartFacts {
    /// `part.Name`, the object's name. Empty where the region holds no such
    /// part, as `resolveNamePositionRegionName` leaves it (356-358).
    pub name: String,
    /// The absolute position as `"(" + (int)pos.X + ", " + (int)pos.Y + ", " +
    /// (int)pos.Z + ")"` (352), the C# `(int)` cast truncating toward zero.
    /// Empty where the region holds no such part.
    pub position: String,
    /// `RegionInfo.RegionName + " (" + WorldLocX + ", " + WorldLocY + ")"`
    /// (338-339). Empty where the region holds no such part.
    pub region: String,
    /// Whether the region holds the part at all: `findPrim` answered non-null
    /// (329-347). False is the pin's `resolveNamePositionRegionName` false,
    /// which `SendEmail` answers by returning after its throttles (424-425).
    pub present: bool,
    /// The part UUIDs the region holds, the set `IsLocal` would answer for
    /// (`EmailModule.cs` 316-327). Capped at [`LOCAL_PRIM_CAP`]; the frame
    /// reports on `email.local-prims` where the population passes the cap.
    pub local: Vec<Uuid>,
    /// `parent.OwnerID` (21587, 21602), and the sender a targeted send is
    /// charged to. The pin derives nothing: `SceneObjectGroup.OwnerID` returns
    /// `m_rootPart.OwnerID` (`SceneObjectGroup.cs` 2062-2067 at Pin10
    /// `7dbaf74dd6`) and `SceneObjectPart.OwnerID` returns `_ownerID`
    /// (1540-1545), which `SceneObjectGroup.SetOwner(agent, group)` fills from
    /// its **first** argument (3917-3928) and every caller passes an avatar to
    /// — `SceneGraph.cs` 2209, `BuySellModule.cs` 133, `LSL_Api.cs` 4255,
    /// `LSLSystemAPI.cs` 3981. The framework's one `OwnerID = GroupID`
    /// assignment is `SceneObjectPartInventory.cs` 1427 and is an inventory
    /// item and not a scene part, so a group-owned part's owner is the avatar
    /// here and not the group, and reading the group instead would send a mail
    /// the pin does not send. Nil where the region holds no such part.
    pub group_owner: Uuid,
    /// `parent.GroupID` (21587), which the same `SetOwner` fills from its
    /// second argument and which is nil for an ungrouped part. The guard at
    /// 21587 compares the two fields and returns, and Ferroan reproduces the
    /// comparison without reinterpreting it: under two plain fields an
    /// ungrouped part (an avatar and nil) and a group-owned one (an avatar and
    /// a group) both fail it, so what the guard admits is the pin's behaviour
    /// and not a reading of its intent. The recording reaches it by building an
    /// arrangement where the two are equal, which is the only way to.
    pub group_id: Uuid,
    /// `parent.RootPart.CreatorID` (21593): the recipient target 1 mails, and
    /// the creator the script's own item must match for it to mail at all.
    pub root_creator: Uuid,
    /// Whether the part holds the script's own item at all:
    /// `m_host.Inventory?.GetInventoryItem(m_itemID)` answered non-null (21592).
    /// The pin's `item == null` is its own return and not a nil creator, so the
    /// two are carried apart: a real item's `CreatorID` is the creator's UUID
    /// and nil is not one it can hold.
    pub item_present: bool,
    /// The script's own item's `CreatorID`, the value 21593 compares against
    /// `parent.RootPart.CreatorID`. Nil where the part holds no such item.
    pub item_creator: Uuid,
}

impl PartFacts {
    /// The facts for a part the region does not hold: the pin's
    /// `resolveNamePositionRegionName` false, with the three texts left empty
    /// (356-358) and the group and creator ids left nil, which is what a
    /// `SceneObjectGroup` the scene no longer holds answers too.
    pub fn absent() -> Self {
        Self {
            name: String::new(),
            position: String::new(),
            region: String::new(),
            present: false,
            local: Vec::new(),
            group_owner: Uuid::nil(),
            group_id: Uuid::nil(),
            root_creator: Uuid::nil(),
            item_present: false,
            item_creator: Uuid::nil(),
        }
    }
}

/// The largest local-prim set one part-facts answer carries (Q370).
///
/// The pin bounds nothing here — `IsLocal` walks every scene per lookup
/// (`EmailModule.cs` 316-327) — and Ferroan copies the set across a channel, so
/// it needs a bound of its own. The cap is the region's own object bound,
/// `MAX_REGION_OBJECTS` (`crates/ferroan-scene/src/objects.rs` 137, 100,000),
/// so a region that admits no more parts than the cap answers the pin's own
/// membership for every prim it holds and the divergence is unreachable; the
/// readout is the frame's, on `email.local-prims`, and a region past the cap
/// has already refused the part that would have crossed it.
pub const LOCAL_PRIM_CAP: usize = 100_000;

/// The seat the frame installs for the email family's lane bodies (Q370).
///
/// The script thread holds one of these for the region, the shape
/// [`ServiceDoorSource`](crate::ServiceDoorSource) takes, and every region start
/// after it boxes its three email bodies over it. A thread the region handed
/// none — and a body whose frame has stopped — answers `None`, which every
/// caller here reads as the pin's null guard.
pub trait PartFactsAsk: Send + Sync {
    /// The facts for one part and one script item, or `None` when the frame is
    /// gone. `prim` is `m_host.UUID` and `item` is `m_itemID`
    /// (`LSLSystemAPI.cs` 15440, 21592 at Pin10).
    fn part_facts(&self, prim: Uuid, item: Uuid) -> Option<PartFacts>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The absent answer is the pin's `resolveNamePositionRegionName` false:
    /// the three texts empty (356-358) and every id nil, so a body that mails
    /// from it charges a nil owner and matches no target.
    #[test]
    fn the_absent_facts_carry_no_text_and_no_ids() {
        let facts = PartFacts::absent();
        assert!(!facts.present);
        assert!(facts.name.is_empty());
        assert!(facts.position.is_empty());
        assert!(facts.region.is_empty());
        assert!(facts.local.is_empty());
        assert_eq!(facts.group_owner, Uuid::nil());
        assert_eq!(facts.group_id, Uuid::nil());
        assert_eq!(facts.root_creator, Uuid::nil());
        assert!(!facts.item_present);
        assert_eq!(facts.item_creator, Uuid::nil());
    }
}
