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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (ObjectOwner 3581–3653: the god gate 3584–3588, the linkset
//      deduplication 3592–3600, the god branch 3604–3618, the deed branch
//      3619–3643 and the second properties walk 3646–3652)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanDeedObject 1198–1235, GroupMemberPowers 562–574)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (CanDeedObject 1017–1033, IsGod 883–895)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (SetOwnerId 3190–3206, SetGroup 6597–6617,
//      ScheduleGroupForFullUpdate 4047–4063, TriggerOwnerOrGroupChanged
//      410–421)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (SetGroup 4217–4230, ApplyNextOwnerPermissions 5645–5657,
//      ScheduleFullUpdate 3399–3414)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (ChangeInventoryOwner 234–261, ChangeInventoryGroup 267–292,
//      ApplyNextOwnerPermissions 1820–1831)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs
//     (EffectiveGroupPerms 305–316, EffectiveOwnerPerms 333–344,
//      AggregatePerms 346–445, InvalidateEffectivePerms 274–278,
//      ApplyNextOwnerPermissions 477–484)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (GroupID 688–693 and OwnerID 2062–2067, the two the gate reads off the
//      group and which are the root part's)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// GroupPowers follows OpenMetaverse at libopenmetaverse
// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet UtopiaSkye.OpenMetaverse
// 1.2.9), read out of the assembly, not from a viewer. The enum's dump is
// docs/found/Q33e.md's 2026-12-11 provenance bullet, which records the run and
// the fourteen bits the groups service names; this row needed the one name
// beside them that a gate asks for.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `ObjectOwner` packet's two operations (Q757, P5.6b): the gate that
//! admits a deed, and the two plans the pin's body runs.
//!
//! `ObjectOwner` (100) reaches [`plan_deed`] and [`plan_god_set_owner`]
//! through `HandleObjectOwner` (`LLClientView.cs` 11536–11547) and
//! `Scene.ObjectOwner` (`Scene.Inventory.cs` 3581–3653), which
//! `Scene.cs` 3660 subscribes. Neither plan stores or sends: the caller
//! commits the parts it returns through [`crate::StoredScene`]'s owner
//! methods and makes the two sends the body makes — `ScheduleGroupForFullUpdate`
//! (3617, 3635) as the frame's offer and the commit's per-part wire-CRC step,
//! and the second walk's `SendPropertiesToClient(remoteClient)` (3651) as the
//! frame's properties offer over the packet's own raw list.
//!
//! A refused deed is the pin's `continue` (3622): that linkset is left and
//! the next one is walked, and the second walk still runs over every id, so
//! the asker hears the properties of an object that did not move. The god
//! gate's refusal (3586–3587) is a `return`, not a `continue`: it skips both
//! loops, so a caller who is not a god and names an owner gets nothing at
//! all, properties included.
//!
//! Three of the pin's words have no counterpart here and are recorded in
//! `docs/found/Q757.md`. The fourth, `TaskInventoryItem.OwnerChanged` (254,
//! 1827), had none when this module was written and Q897's review carried it
//! over: [`crate::InventoryItem::owner_changed`] is the row's word now, both
//! setters below write it as 254 and 1827 do, and
//! [`crate::StoredScene::owner_changed_scripts`] is the read the pin's
//! `ResumeScripts` (1999–2034) takes at 2027 and
//! [`crate::StoredScene::clear_item_owner_changed`] the clear it takes at 2030;
//! the walk that runs both is `frame/scene_rez_new_script.rs`'s
//! `resume_group_scripts`. `docs/found/Q757.md`
//! records the gap and its closing. What is left without a counterpart:
//! `InvalidateEffectivePerms` (3634), whose cached masks
//! Ferroan does not keep — `client_flags::LinksetPermissions::from_parts` folds
//! the linkset's on read; `HasGroupChanged` and `HasInventoryChanged`
//! (257–258, 284–285, 6610), no aggregate to flip; and
//! `TriggerOwnerOrGroupChanged` (3205, 6616), which reaches
//! `EventManager.TriggerObjectOwnerOrGroupChanged` and no Ferroan subscriber.

use uuid::Uuid;

use crate::ObjectPart;
use crate::client_flags::{LinksetPermissions, PermissionMode, TargetPart};
use ferroan_types::PERM_TRANSFER;

/// `GroupPowers` (OpenMetaverse `GroupPowers`), the one power this row's gate
/// asks for.
pub mod powers {
    /// `GroupPowers.DeedObject`, bit 36: the power `CanDeedObject`
    /// (`PermissionsModule.cs` 1231) asks of the deeding agent in the target
    /// group.
    ///
    /// The enum is not in the pin's source, so the value is read out of the
    /// shipped assembly — `UtopiaSkye.OpenMetaverse` 1.2.9,
    /// `lib/net10.0/OpenMetaverse.dll` — by the same route
    /// `docs/found/Q33e.md`'s provenance bullet records for the fourteen bits
    /// `crates/ferroan-services/src/groups/rules.rs` names, and cross-checked
    /// three ways here: the dump's own name at the exponent, `DeedObject` at
    /// 68719476736 = 1 << 36; the two higher bits of the same enumeration that
    /// Ferroan already carries, `ObjectManipulate` at 1 << 38 and
    /// `ObjectSetForSale` at 1 << 39 (`client_flags.rs`), which fix the exponent
    /// scale they sit on; and `OFFICERS_POWERS`
    /// (`crates/ferroan-services/src/groups/service.rs` 275), whose own doc
    /// names `DeedObject` among the officer powers at 267 and whose value
    /// 560_750_921_775_310 carries bit 36.
    pub const DEED_OBJECT: u64 = 1 << 36;
}

/// The region's answers to the pin's permission and presence questions for
/// [`can_deed_object`]. Every field names its C# call; the frame resolves them
/// from the cached state it holds, and the group service is never reached from
/// the region's frame — `memberships` reads the login-time cache the region
/// fetched asynchronously when the presence was created, so an unreachable
/// service leaves the map empty and the gate answers no.
pub struct DeedContext<'a> {
    /// `sp.UUID`, the asker (`PermissionsModule.cs` 1218 compares the object's
    /// owner against it).
    pub agent: Uuid,
    /// `m_bypassPermissions` (1201), which the region installs from
    /// `serverside_object_permissions` through `PermissionMode`: `NoModule` is
    /// the region with no `DefaultPermissionsModule`, where the facade's
    /// handler list is empty and `Scene.Permissions.CanDeedObject` (1017–1033)
    /// falls through to its `return true` (1032).
    pub mode: PermissionMode,
    /// `m_bypassPermissionsValue` (1201), the permissions console's forced
    /// result under bypass, true from its initializer (81–82) and changed only
    /// by the console, whose setter is not ported.
    pub bypass_value: bool,
    /// `sp.IsGod` (1214) — `ScenePresence.IsGod` (`GodController.cs` 128), the
    /// god mark, and not the administrator rule the packet's own gate at
    /// `Scene.Inventory.cs` 3584 reads.
    pub is_god: bool,
    /// `sp is null || sp.IsDeleted` (1203): the asker has a live presence in
    /// this scene. The facade folds the same null before it reaches the module
    /// (`Scene.Permissions.cs` 1022–1023, `client.SceneAgent is null`).
    pub present: bool,
    /// `client.IsGroupMember(groupID)` (`LLClientView.cs` 421) and
    /// `client.GetGroupPowers(groupID)` (8474–8482), which
    /// `GroupMemberPowers` (`PermissionsModule.cs` 562–574) reads in that
    /// order. `None` is the cache's absent key, which is not a member;
    /// `Some(0)` is a member whose role carries no powers, and the gate
    /// refuses it at 1231 exactly as it refuses `None`.
    pub memberships: &'a dyn Fn(Uuid) -> Option<u64>,
}

/// `PermissionsModule.CanDeedObject` (1198–1235) behind its facade
/// (`Scene.Permissions.cs` 1017–1033), in the pin's own order. `root` is the
/// linkset's root, because the pin's `sog.GroupID` (688–693) and `sog.OwnerID`
/// (2062–2067) are `m_rootPart`'s, and `masks` the group's aggregate the way
/// `AggregatePerms` (346–445) computes it: `masks.group` is
/// `EffectiveGroupPerms` (305–316, `group & owner` at 407–411) and
/// `masks.effective_owner` is `EffectiveOwnerPerms` (333–344).
///
/// `target` is the packet's `GroupID`. The gate asks for the group the object
/// is *already* in (1206–1208), so a deed can only ever name the group the
/// linkset shares with; the caller's zero test is asked twice, once by the
/// facade at `Scene.Permissions.cs` 1022 and once by the module at 1203, and
/// the first of the two runs before either mode arm.
pub fn can_deed_object(
    ctx: &DeedContext<'_>,
    root: TargetPart,
    masks: &LinksetPermissions,
    target: Uuid,
) -> bool {
    // `Scene.Permissions.cs` 1022–1023, the facade's own refusals: they sit
    // inside `if (handler is not null)` and run *before* the handler loop, so
    // they bind a region that has a module in either mode and `PermissionsModule.cs`
    // 1201's bypass return is only reached after them. A nil target or an asker
    // with no presence is therefore refused under bypass exactly as under
    // enforce, and the packet's own `GroupID` zero cannot reach [`plan_deed`] to
    // rewrite the owner with nil. The handler-less facade — no
    // `DefaultPermissionsModule`, which is `NoModule` — never runs them and
    // answers true at 1032.
    //
    // `client is null` is the same reading as `!ctx.present` here: the frame
    // resolves a presence for the packet's agent, so an agent with no presence
    // has no `client.SceneAgent` either. `sog is null` cannot happen — the
    // caller's lookup answers a root it holds before the gate is reached.
    if ctx.mode != PermissionMode::NoModule && (target.is_nil() || !ctx.present) {
        return false;
    }
    // 1201 runs before every rule below it.
    match ctx.mode {
        PermissionMode::NoModule => return true,
        PermissionMode::Bypass => return ctx.bypass_value,
        PermissionMode::Enforce => {}
    }
    // 1203–1204: what is left of the module's own list is the group's
    // `IsDeleted` and the presence's `IsDeleted`. The group's is Ferroan's gone
    // or hidden linkset, which the caller's lookup answers before it gets here,
    // and the presence's the frame's own state.
    // 1206–1208, "object has group already?": the deed may only go to the
    // group the object already names.
    if root.group_id != target {
        return false;
    }
    // 1210–1212, "is effectivelly shared?": a linkset shared with nobody in
    // the group is not deedable, whatever the asker holds.
    if masks.group == 0 {
        return false;
    }
    // 1214–1215: a god-level builder needs no membership and no ownership.
    if ctx.is_god {
        return true;
    }
    // 1217–1219, "owned by requester?".
    if root.owner_id != ctx.agent {
        return false;
    }
    // 1221–1223, "owner can transfer?".
    if masks.effective_owner & PERM_TRANSFER == 0 {
        return false;
    }
    // 1225–1228, "group member?": `GroupMemberPowers` (562–574) reads the
    // presence's controlling client, whose membership cache the frame holds.
    let Some(held) = (ctx.memberships)(target) else {
        return false;
    };
    // 1230–1232, "has group rights?".
    held & powers::DEED_OBJECT != 0
}

/// `SceneObjectGroup.SetOwnerId` (3190–3206) over every part of the linkset.
///
/// The pin's whole body sits inside `part.OwnerID.NotEqual(userId)`, so a part
/// that already carries the new owner keeps its own `LastOwnerID` and is not
/// rewritten, and the inner `part.GroupID.NotEqual(part.OwnerID)` keeps the
/// part's group from being recorded as its own previous owner — the case of an
/// object already deeded to a group, whose parts carry the group as both.
/// `SetOwnerId` writes no group and folds no permissions: that is what
/// separates it from `SetOwner` (3918–3944), which [`crate::buy`] ports for
/// the sale and the temp wearer.
pub fn set_owner_id(parts: &mut [ObjectPart], owner: Uuid) {
    for part in parts.iter_mut() {
        if part.owner_id != owner {
            if part.group_id != part.owner_id {
                part.last_owner_id = part.owner_id;
            }
            part.owner_id = owner;
        }
    }
}

/// `SceneObjectPartInventory.ChangeInventoryOwner` (234–261) over one part's
/// task inventory.
///
/// The pin's two early returns are the null part (236–237), which a Ferroan
/// part always has, and the empty inventory (240–244), which returns before
/// the serial moves — so a part with no contents keeps the serial it loaded
/// with. The two grant words the pin zeroes (252–253) land here as they do on the
/// buy path (`crate::StoredScene::give_to_temp_wearer`), which records the same
/// reading, and so does `item.OwnerChanged = true` (254), which Q897's review
/// carried over: the row carries the word now and
/// [`crate::StoredScene::owner_changed_scripts`] reads it. The pin sets it for
/// every item in the loop and not only the ones whose owner moved, so it is set
/// here too and not inside the `owner != item.owner_id` test.
pub fn change_inventory_owner(part: &mut ObjectPart, owner: Uuid) {
    if part.items.is_empty() {
        return;
    }
    for item in &mut part.items {
        if owner != item.owner_id {
            item.last_owner_id = item.owner_id;
        }
        item.owner_id = owner;
        item.perms_mask = 0;
        item.perms_granter = Uuid::nil();
        item.owner_changed = true;
    }
    // The serial moves last here and first in [`change_inventory_group`], as
    // the pin's two methods order it (259 against 278).
    part.inventory_serial = Some(part.inventory_serial.unwrap_or(0).wrapping_add(1));
}

/// `SceneObjectPartInventory.ChangeInventoryGroup` (267–292) over one part's
/// task inventory, with the group write `SceneObjectPart.SetGroup` (4217–4230)
/// carries beside it.
///
/// `SetGroup`'s `++PseudoCRC` (4224) and `UpdateFlag |= PrimUpdateFlags
/// .FullUpdate` (4228–4229) are the commit's per-part wire-CRC step and the
/// frame's full offer, not stored words, and `ChangeInventoryGroup`'s
/// `HasInventoryChanged` and `ParentGroup.HasGroupChanged` (284–285) behind
/// the `!IsAttachment` guard (282) have no counterpart — the guard therefore
/// changes nothing this method can show, and the serial moves on every part
/// with contents whatever the attachment state.
pub fn change_inventory_group(part: &mut ObjectPart, group: Uuid) {
    part.group_id = group;
    if part.items.is_empty() {
        return;
    }
    part.inventory_serial = Some(part.inventory_serial.unwrap_or(0).wrapping_add(1));
    for item in &mut part.items {
        item.group_id = group;
    }
}

/// The next-owner fold `SceneObjectGroup.ApplyNextOwnerPermissions`
/// (`SceneObjectGroup.Inventory.cs` 477–484) runs over every part: each part's
/// `SceneObjectPart.ApplyNextOwnerPermissions` (5645–5657), whose four mask
/// words and inventory fold [`crate::prim_flags::apply_next_owner`] already
/// ports, and whose `Inventory.ApplyNextOwnerPermissions`
/// (`SceneObjectPartInventory.cs` 1820–1831) narrows the three item words and
/// zeroes the two grant words, and sets `item.OwnerChanged` (1827) as
/// [`change_inventory_owner`] sets it at 254: the fold is an owner change as far
/// as the script thread is concerned, and
/// [`crate::StoredScene::owner_changed_scripts`] reads it, so the next group-wide
/// resume posts the item's `changed(CHANGED_OWNER)`.
///
/// `AggregateInnerPerms()` (5656) is not run: it recomputes the group's
/// aggregated inner permission words, which [`crate::prim_flags::
/// apply_next_owner`]'s own doc records as changing none of the masks this
/// fold writes, and Ferroan caches no aggregate to recompute.
fn apply_next_owner_permissions(parts: &mut [ObjectPart]) {
    crate::prim_flags::apply_next_owner(parts);
    for part in parts.iter_mut() {
        for item in &mut part.items {
            // 1827, between the three folds `prim_flags::apply_next_owner` ran
            // and the two grant words below.
            item.owner_changed = true;
            item.perms_mask = 0;
            item.perms_granter = Uuid::nil();
        }
    }
}

/// The deed branch (`Scene.Inventory.cs` 3624–3642): `SetOwnerId(groupID)`,
/// the next-owner fold, `InvalidateEffectivePerms` and then
/// `ChangeInventoryOwner(groupID)` per part.
///
/// `SetGroup` is **not** run on this branch, so the contents keep the group id
/// they carried before the deed: the pin's deed branch moves the owner and
/// nothing else's group, and the gate (1206–1208) has already proved the
/// object names the target group. `InvalidateEffectivePerms` (3634) has no
/// counterpart — Ferroan caches no effective masks to invalidate — and the
/// commented-out `RootPart.GroupMask = RootPart.OwnerMask` (3626–3628) and
/// the comment above it that explains why the permissions stay are the pin's
/// own, and this port keeps its answer: the fold narrows what it narrows.
pub fn plan_deed(parts: &mut [ObjectPart], group: Uuid) {
    set_owner_id(parts, group);
    apply_next_owner_permissions(parts);
    for part in parts.iter_mut() {
        change_inventory_owner(part, group);
    }
}

/// The god branch (`Scene.Inventory.cs` 3604–3618): `SetOwnerId(ownerID)`
/// (3606), `SetGroup(groupID, remoteClient)` (3607) and then
/// `ChangeInventoryOwner(ownerID)` per part (3613) with its owner-changed
/// event (3614), before the schedule at 3617.
///
/// `SetGroup` runs here and only here, so the god's set-owner moves the
/// contents' group as well as the parts' own, and the serial therefore moves
/// twice on every part with contents — once in [`change_inventory_group`]
/// (278) and once in [`change_inventory_owner`] (259). `remoteClient` reaches
/// `SceneObjectPart.SetGroup`'s commented-out `SendPropertiesToClient` (4227)
/// and to nothing else, so the frame's second walk carries it.
pub fn plan_god_set_owner(parts: &mut [ObjectPart], owner: Uuid, group: Uuid) {
    set_owner_id(parts, owner);
    for part in parts.iter_mut() {
        change_inventory_group(part, group);
    }
    for part in parts.iter_mut() {
        change_inventory_owner(part, owner);
    }
}

/// The wire-CRC steps `ScheduleGroupForFullUpdate` (`SceneObjectGroup.cs`
/// 4047–4063) leaves on each part of the linkset: it runs `ScheduleFullUpdate`
/// on the root and on every child, and each of those increments `PseudoCRC`
/// once (`SceneObjectPart.cs` 3404), so every part takes one step.
///
/// The god branch takes a second step on every part: `SceneObjectGroup.SetGroup`
/// (6606) reaches `SceneObjectPart.SetGroup`'s own `++PseudoCRC` (4224) before
/// the schedule runs, so the deed takes [`DEED_STEPS`] and the god set-owner
/// takes [`GOD_STEPS`].
pub const DEED_STEPS: u32 = 1;
pub const GOD_STEPS: u32 = 2;

/// Which of the pin's two branches the packet took, with the part mutations
/// and the wire-CRC steps each one leaves behind. The frame resolves one per
/// admitted linkset and hands it to the store's commit, which applies
/// [`OwnerPlan::apply`] over its clone of the group and revises every part's
/// block by [`OwnerPlan::steps`].
///
/// The two variants are the packet's own fork at `Scene.Inventory.cs` 3604,
/// `ownerID.IsNotZero()`: the true arm names an owner and takes the god branch,
/// and the else arm at 3619 is the deed, which [`can_deed_object`] gates first.
/// A caller who is neither a god nor naming an owner is refused at
/// 3584–3588 before either fork runs, so no plan exists for it and neither
/// branch's offers go out.
pub enum OwnerPlan {
    /// 3619–3643: a member deeding the linkset to the group it already names.
    Deed {
        /// The packet's `GroupID`, which the gate (1206–1208) has proved the
        /// root already carries, so writing it again would change nothing.
        group: Uuid,
    },
    /// 3604–3618: an administrator naming a new owner.
    SetOwner {
        /// The packet's `OwnerID`, non-nil by the branch's own test (3604).
        owner: Uuid,
        /// The packet's `GroupID`. The branch writes it through `SetGroup`
        /// (6597–6617), which carries no permission check of its own, so a nil
        /// group here un-groups the linkset.
        group: Uuid,
    },
}

impl OwnerPlan {
    /// The part mutations, in the pin's order: [`plan_deed`] for the deed and
    /// [`plan_god_set_owner`] for the god's set-owner.
    pub fn apply(&self, parts: &mut [ObjectPart]) {
        match self {
            Self::Deed { group } => plan_deed(parts, *group),
            Self::SetOwner { owner, group } => plan_god_set_owner(parts, *owner, *group),
        }
    }

    /// The `PseudoCRC` steps each part of the linkset takes: [`DEED_STEPS`] for
    /// the deed and [`GOD_STEPS`] for the god's set-owner.
    pub fn steps(&self) -> u32 {
        match self {
            Self::Deed { .. } => DEED_STEPS,
            Self::SetOwner { .. } => GOD_STEPS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InventoryItem;
    use crate::xml::blank_part;

    /// A part shaped like the pin's `sog`: owned by `owner`, in `group`, every
    /// mask word set so the transfer bit the gate's 1222 reads is present, and
    /// no contents — [`row`] adds one where a test needs it.
    fn part(owner: Uuid, group: Uuid) -> ObjectPart {
        let mut part = blank_part();
        part.owner_id = owner;
        part.group_id = group;
        part.base_mask = u32::MAX;
        part.owner_mask = u32::MAX;
        part.group_mask = u32::MAX;
        part.everyone_mask = u32::MAX;
        part.next_owner_mask = u32::MAX;
        part
    }

    fn masks_of(part: &ObjectPart) -> LinksetPermissions {
        LinksetPermissions::from_parts(part, &[])
    }

    fn no_memberships(_: Uuid) -> Option<u64> {
        None
    }

    fn member_of(group: Uuid, powers: u64) -> impl Fn(Uuid) -> Option<u64> {
        move |asked| (asked == group).then_some(powers)
    }

    /// `CanDeedObject`'s happy path (1198–1235): the target group, a live
    /// presence, the linkset's own group, a nonzero effective group permission,
    /// the asker as owner, the transfer bit and the `DeedObject` power in the
    /// target group.
    #[test]
    fn the_deed_gate_answers_a_member_holding_the_power() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let root = part(asker, group);
        let masks = masks_of(&root);
        assert!(
            masks.group != 0,
            "the fixture must be shared with the group"
        );
        let ctx = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: false,
            present: true,
            memberships: &member_of(group, powers::DEED_OBJECT),
        };
        assert!(can_deed_object(&ctx, (&root).into(), &masks, group));
    }

    /// 1231 asks for `DeedObject` and nothing else, so a member whose role
    /// carries the land powers — `LandDeed` at bit 12, `LandRelease` at bit 13,
    /// the two `parcels::ownership::powers` names — is refused: the bit the
    /// gate reads is bit 36 and no other.
    #[test]
    fn a_member_without_the_deed_power_is_refused() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let root = part(asker, group);
        let masks = masks_of(&root);
        let ctx = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: false,
            present: true,
            memberships: &member_of(group, (1 << 12) | (1 << 13)),
        };
        assert!(!can_deed_object(&ctx, (&root).into(), &masks, group));
    }

    /// 1206–1208, "object has group already?": the gate refuses a target the
    /// linkset does not already name, and a zero target never reaches it — the
    /// facade refuses it at `Scene.Permissions.cs` 1022 and the module would
    /// again at 1203. A god is not exempt — the test is above `sp.IsGod` at
    /// 1214.
    #[test]
    fn the_deed_gate_refuses_a_group_the_object_does_not_name() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let root = part(asker, group);
        let masks = masks_of(&root);
        let god = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: true,
            present: true,
            memberships: &member_of(group, powers::DEED_OBJECT),
        };
        assert!(
            !can_deed_object(&god, (&root).into(), &masks, stranger),
            "1207 runs ahead of the god arm at 1214"
        );
        assert!(
            !can_deed_object(&god, (&root).into(), &masks, Uuid::nil()),
            "1203 refuses the zero target"
        );
    }

    /// 1210–1212, "is effectivelly shared?": a linkset whose effective group
    /// permission is zero is refused before the god arm and before the owner
    /// comparison, so even a god deeds nothing to a group the object is not
    /// shared with.
    #[test]
    fn an_unshared_linkset_is_refused() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let mut root = part(asker, group);
        // No group mask on the root and no contents to fold one in from. The
        // base mask must also carry no `Transfer`, because `AggregatePerms`
        // (`SceneObjectGroup.Inventory.cs` 401–404) ORs the owner's transfer
        // bit into the group word otherwise and lifts it back off a nonzero
        // fold; with neither, `group & owner` at 407–411 stays zero.
        root.group_mask = 0;
        root.base_mask &= !ferroan_types::PERM_TRANSFER;
        let masks = masks_of(&root);
        assert_eq!(masks.group, 0, "the fixture must not be shared at all");
        let god = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: true,
            present: true,
            memberships: &member_of(group, powers::DEED_OBJECT),
        };
        assert!(
            !can_deed_object(&god, (&root).into(), &masks, group),
            "1211 answers before the god arm at 1214"
        );
    }

    /// 1214–1215 answers `true` for a god-level builder ahead of the ownership
    /// comparison (1218), the transfer bit (1222) and the membership (1227),
    /// but only once 1203, 1207 and 1211 have passed.
    #[test]
    fn a_god_deeds_an_object_it_does_not_own() {
        let asker = Uuid::from_u128(1);
        let owner = Uuid::from_u128(4);
        let group = Uuid::from_u128(2);
        let root = part(owner, group);
        let masks = masks_of(&root);
        let god = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: true,
            present: true,
            memberships: &no_memberships,
        };
        assert!(can_deed_object(&god, (&root).into(), &masks, group));
        // The same object under a stranger with no membership: 1218 refuses.
        let stranger = DeedContext {
            is_god: false,
            memberships: &no_memberships,
            ..god
        };
        assert!(!can_deed_object(&stranger, (&root).into(), &masks, group));
    }

    /// 1221–1223: the owner's effective permissions must carry `Transfer`, and
    /// the read is `EffectiveOwnerPerms` — `masks.effective_owner`, the
    /// AggregatePerms owner path — not the root's raw `OwnerMask`.
    #[test]
    fn an_owner_without_the_transfer_bit_is_refused() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let mut root = part(asker, group);
        root.owner_mask &= !ferroan_types::PERM_TRANSFER;
        let masks = masks_of(&root);
        assert_eq!(masks.effective_owner & ferroan_types::PERM_TRANSFER, 0);
        let ctx = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: false,
            present: true,
            memberships: &member_of(group, powers::DEED_OBJECT),
        };
        assert!(!can_deed_object(&ctx, (&root).into(), &masks, group));
    }

    /// `GroupMemberPowers` (562–574) reads the presence's client cache, and an
    /// absent key is not a member (421). A member whose role carries no powers
    /// is a member — `IsGroupMember` answers true — and `GetGroupPowers`
    /// answers 0 (8481), so 1231 refuses it exactly as it refuses a stranger.
    /// Both refusals are the gate's, and neither is the cache's.
    #[test]
    fn the_two_absent_power_readings_answer_the_same_refusal() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let root = part(asker, group);
        let masks = masks_of(&root);
        let base = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: false,
            present: true,
            memberships: &no_memberships,
        };
        assert!(!can_deed_object(&base, (&root).into(), &masks, group));
        let zeroed = DeedContext {
            memberships: &member_of(group, 0),
            ..base
        };
        assert!(!can_deed_object(&zeroed, (&root).into(), &masks, group));
        // And the power present answers, which is what makes the two above the
        // gate's and not the fixture's.
        let holder = DeedContext {
            memberships: &member_of(group, powers::DEED_OBJECT),
            ..base
        };
        assert!(can_deed_object(&holder, (&root).into(), &masks, group));
    }

    /// 1201 and the facade: with no permissions module the handler list is
    /// empty and `Scene.Permissions.CanDeedObject` falls through to `return
    /// true` (1032), so a stranger deeds anything to any group the object
    /// already names; under bypass the module answers `m_bypassPermissionsValue`
    /// before every rule of its own, so a false value refuses and a true value
    /// admits.
    ///
    /// The presence is live and the target is a group the object does not name,
    /// which is the shape 1201 is reached in and the one bypass widens:
    /// 1206–1208's group compare sits inside the module, after the bypass
    /// return, so a deeding agent under bypass reaches the group the packet
    /// named whatever the linkset already carries, where the enforced gate
    /// refuses. The facade's two refusals are not part of this widening and are
    /// witnessed by
    /// [`the_facade_refuses_a_nil_target_or_an_absent_presence`].
    #[test]
    fn the_mode_arms_run_ahead_of_every_rule() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        let root = part(asker, Uuid::from_u128(3));
        let masks = masks_of(&root);
        let base = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: false,
            is_god: false,
            present: true,
            memberships: &no_memberships,
        };
        // The target is a stranger's group, so the enforced gate refuses on
        // 1207 before it asks who owns the object or whether the caller holds
        // the group.
        assert!(!can_deed_object(&base, (&root).into(), &masks, group));
        assert!(
            can_deed_object(
                &DeedContext {
                    mode: PermissionMode::NoModule,
                    ..base
                },
                (&root).into(),
                &masks,
                group
            ),
            "the handler-less facade answers true at Scene.Permissions.cs 1032"
        );
        assert!(
            !can_deed_object(
                &DeedContext {
                    mode: PermissionMode::Bypass,
                    ..base
                },
                (&root).into(),
                &masks,
                group
            ),
            "1201 returns m_bypassPermissionsValue, which is false here"
        );
        assert!(
            can_deed_object(
                &DeedContext {
                    mode: PermissionMode::Bypass,
                    bypass_value: true,
                    ..base
                },
                (&root).into(),
                &masks,
                group
            ),
            "and true when the console has not forced it false"
        );
    }

    /// `Scene.Permissions.cs` 1022–1023, the facade's refusals, and the one mode
    /// arm they do not bind. They sit inside `if (handler is not null)` and run
    /// before the handler loop, so a region that has a module — bypass or
    /// enforce — refuses a nil target and an asker with no presence, and
    /// `PermissionsModule.cs` 1201's `m_bypassPermissionsValue` is never reached
    /// for either. The handler-less facade runs none of them and answers true at
    /// 1032, which is what `NoModule` holds.
    ///
    /// The nil target is the packet's own `GroupID` zero, which a connected
    /// viewer can send at a live object it has no business moving. Admitting it
    /// reaches [`plan_deed`] with a nil group, which rewrites the owner, the
    /// next-owner fold and the contents' owner to nil; the pin leaves the object
    /// where it is and still answers the asker's properties.
    #[test]
    fn the_facade_refuses_a_nil_target_or_an_absent_presence() {
        let asker = Uuid::from_u128(1);
        let group = Uuid::from_u128(2);
        // A linkset its asker owns and shares with the target group, holding
        // `DeedObject` there, so every rule below the facade's admits it. The
        // control is what makes the refusals below the facade's and not the
        // fixture's.
        let root = part(asker, group);
        let masks = masks_of(&root);
        let live = DeedContext {
            agent: asker,
            mode: PermissionMode::Enforce,
            bypass_value: true,
            is_god: false,
            present: true,
            memberships: &member_of(group, powers::DEED_OBJECT),
        };
        assert!(can_deed_object(&live, (&root).into(), &masks, group));

        // 1022's `targetGroupID.IsZero()`, under both modes that have a module.
        let bypass = DeedContext {
            mode: PermissionMode::Bypass,
            ..live
        };
        assert!(
            !can_deed_object(&bypass, (&root).into(), &masks, Uuid::nil()),
            "1201's bypass return runs after 1022, not before it"
        );
        assert!(!can_deed_object(&live, (&root).into(), &masks, Uuid::nil()));
        // A god mark does not lift it: 1022 runs ahead of 1214 as well as of
        // 1201.
        let god = DeedContext {
            is_god: true,
            ..bypass
        };
        assert!(!can_deed_object(&god, (&root).into(), &masks, Uuid::nil()));

        // 1022's `client.SceneAgent is null`: an asker with no presence, the
        // target live and the object otherwise deedable.
        let absent = DeedContext {
            present: false,
            ..bypass
        };
        assert!(!can_deed_object(&absent, (&root).into(), &masks, group));
        assert!(!can_deed_object(
            &absent,
            (&root).into(),
            &masks,
            Uuid::nil()
        ));
        assert!(!can_deed_object(
            &DeedContext {
                present: false,
                ..live
            },
            (&root).into(),
            &masks,
            group
        ));

        // The handler-less facade runs none of them (1032), a nil target and an
        // absent presence alike.
        let handlerless = DeedContext {
            mode: PermissionMode::NoModule,
            ..absent
        };
        assert!(can_deed_object(
            &handlerless,
            (&root).into(),
            &masks,
            Uuid::nil()
        ));
        assert!(can_deed_object(&handlerless, (&root).into(), &masks, group));
    }

    /// `SetOwnerId` (3190–3206) on a linkset of two parts, one of which already
    /// carries the new owner: the rewritten part records its previous owner in
    /// `LastOwnerID` only when its group is not its own owner, and the part
    /// that already matches keeps both words.
    #[test]
    fn set_owner_id_records_the_previous_owner_and_skips_a_part_that_matches() {
        let mut first = part(Uuid::from_u128(1), Uuid::from_u128(2));
        let mut second = part(Uuid::from_u128(9), Uuid::from_u128(9));
        first.last_owner_id = Uuid::from_u128(7);
        second.last_owner_id = Uuid::from_u128(8);
        let mut parts = [first, second];
        let new_owner = Uuid::from_u128(3);
        set_owner_id(&mut parts, new_owner);
        assert_eq!(parts[0].owner_id, new_owner);
        assert_eq!(
            parts[0].last_owner_id,
            Uuid::from_u128(1),
            "3199–3200 records the part's own owner when its group differs"
        );
        assert_eq!(
            parts[1].owner_id, new_owner,
            "3197 admits a part whose owner differs and 3201 writes the new one"
        );
        assert_eq!(
            parts[1].last_owner_id,
            Uuid::from_u128(8),
            "3199 keeps a part whose group is its own owner out of the record"
        );
    }

    /// One task-inventory row, built the way `take.rs`'s helper builds one.
    fn row(owner: Uuid, last_owner: Uuid, granter: Uuid) -> InventoryItem {
        InventoryItem {
            item_id: Uuid::nil(),
            parent_part_id: Uuid::nil(),
            asset_id: Uuid::nil(),
            parent_id: Uuid::nil(),
            inv_type: 0,
            asset_type: 0,
            name: String::new(),
            description: String::new(),
            creation_date: 0,
            creator_id: String::new(),
            xml_creator_data: None,
            owner_id: owner,
            last_owner_id: last_owner,
            group_id: Uuid::nil(),
            next_permissions: u32::MAX,
            current_permissions: u32::MAX,
            base_permissions: u32::MAX,
            everyone_permissions: u32::MAX,
            group_permissions: u32::MAX,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: granter,
            perms_mask: 7,
            owner_changed: false,
        }
    }

    /// `ChangeInventoryOwner` (234–261): the previous owner is recorded only
    /// where it differs, the two grant words are zeroed, and the serial moves
    /// once — or not at all on an empty inventory, which returns at 240–244
    /// before the increment at 259.
    #[test]
    fn change_inventory_owner_moves_the_rows_and_the_serial() {
        let new_owner = Uuid::from_u128(3);
        let mut with = part(Uuid::from_u128(1), Uuid::from_u128(2));
        with.inventory_serial = Some(4);
        with.items.push(row(
            Uuid::from_u128(5),
            Uuid::from_u128(6),
            Uuid::from_u128(8),
        ));
        change_inventory_owner(&mut with, new_owner);
        let item = &with.items[0];
        assert_eq!(item.owner_id, new_owner, "251");
        assert_eq!(item.last_owner_id, Uuid::from_u128(5), "248–249");
        assert_eq!(item.perms_mask, 0, "252");
        assert_eq!(item.perms_granter, Uuid::nil(), "253");
        assert_eq!(with.inventory_serial, Some(5), "259");

        // A row that already carries the new owner keeps its own record.
        let mut same = part(Uuid::from_u128(1), Uuid::from_u128(2));
        same.items
            .push(row(new_owner, Uuid::from_u128(6), Uuid::nil()));
        change_inventory_owner(&mut same, new_owner);
        assert_eq!(
            same.items[0].last_owner_id,
            Uuid::from_u128(6),
            "248 records the previous owner only where it differs"
        );

        let mut empty = part(Uuid::from_u128(1), Uuid::from_u128(2));
        empty.inventory_serial = Some(4);
        change_inventory_owner(&mut empty, new_owner);
        assert_eq!(
            empty.inventory_serial,
            Some(4),
            "240–244 returns before the serial moves"
        );
    }

    /// `ChangeInventoryGroup` (267–292) with the group write `SetGroup`
    /// (4217–4229) carries: the part's own group moves, every row's group moves
    /// with it, and the serial moves **first** here (278) where
    /// `ChangeInventoryOwner` moves it last (259). An empty inventory moves
    /// neither the rows nor the serial, as 273–277 answers.
    #[test]
    fn change_inventory_group_moves_the_part_and_its_rows() {
        let group = Uuid::from_u128(2);
        let mut with = part(Uuid::from_u128(1), Uuid::nil());
        with.inventory_serial = Some(4);
        with.items
            .push(row(Uuid::from_u128(5), Uuid::nil(), Uuid::nil()));
        change_inventory_group(&mut with, group);
        assert_eq!(with.group_id, group, "4222");
        assert_eq!(with.items[0].group_id, group, "289");
        assert_eq!(
            with.items[0].owner_id,
            Uuid::from_u128(5),
            "288–289 writes the group and nothing else"
        );
        assert_eq!(with.inventory_serial, Some(5), "278");

        let mut empty = part(Uuid::from_u128(1), Uuid::nil());
        empty.inventory_serial = Some(4);
        change_inventory_group(&mut empty, group);
        assert_eq!(empty.group_id, group, "4222 writes the part regardless");
        assert_eq!(
            empty.inventory_serial,
            Some(4),
            "273–277 returns before the serial moves"
        );
    }

    /// The god branch (3606–3615) on a two-part linkset whose contents carry
    /// their own owner and group: `SetOwnerId` moves both parts' owners and
    /// records their previous ones, `SetGroup` moves both parts' groups and
    /// both inventories' rows, and `ChangeInventoryOwner` then moves the rows
    /// to the new owner and zeroes their grant words. The serial therefore
    /// moves **twice** on every part with contents — once per method, as the
    /// pin's two increments (278 and 259) do — and the contents' group stays
    /// where `SetGroup` put it, because `ChangeInventoryOwner` writes no group.
    #[test]
    fn the_god_branch_moves_owner_group_and_contents_together() {
        let owner = Uuid::from_u128(3);
        let group = Uuid::from_u128(2);
        let mut first = part(Uuid::from_u128(1), Uuid::nil());
        let mut second = part(Uuid::from_u128(1), Uuid::nil());
        first.inventory_serial = Some(4);
        first.items.push(row(
            Uuid::from_u128(5),
            Uuid::from_u128(6),
            Uuid::from_u128(8),
        ));
        second.inventory_serial = None;
        second.items.push(row(
            Uuid::from_u128(5),
            Uuid::from_u128(6),
            Uuid::from_u128(8),
        ));
        let mut parts = [first, second];
        plan_god_set_owner(&mut parts, owner, group);
        for part in &parts {
            assert_eq!(part.owner_id, owner, "3606");
            assert_eq!(part.group_id, group, "3607 through 6606 and 4225");
            assert_eq!(part.last_owner_id, Uuid::from_u128(1), "3199–3200");
            assert_eq!(part.items[0].owner_id, owner, "3613 through 251");
            assert_eq!(part.items[0].group_id, group, "6607 through 289");
            assert_eq!(part.items[0].last_owner_id, Uuid::from_u128(5), "248–249");
            assert_eq!(part.items[0].perms_mask, 0, "252");
            assert_eq!(part.items[0].perms_granter, Uuid::nil(), "253");
        }
        assert_eq!(parts[0].inventory_serial, Some(6), "278 then 259");
        assert_eq!(
            parts[1].inventory_serial,
            Some(2),
            "a part that loaded with no serial starts at 0 and takes both increments"
        );
    }

    /// The deed branch (3624–3642): `SetOwnerId` moves the owner, the
    /// next-owner fold narrows the four mask words and the three item words and
    /// zeroes the grant words, and `ChangeInventoryOwner` moves the rows to the
    /// group. `SetGroup` does **not** run on this branch, so the contents'
    /// group is whatever the linkset carried before, and the serial moves once
    /// per part with contents.
    #[test]
    fn the_deed_branch_folds_and_moves_the_owner_and_leaves_the_group_alone() {
        let group = Uuid::from_u128(2);
        let mut root = part(Uuid::from_u128(1), group);
        // A next-owner word narrower than the current one, so the fold has
        // something to take away: `5650–5652` narrows the three words and
        // `5653` zeroes the group's.
        root.next_owner_mask = ferroan_types::PERM_MOVE | ferroan_types::PERM_TRANSFER;
        root.items.push(row(
            Uuid::from_u128(5),
            Uuid::from_u128(6),
            Uuid::from_u128(8),
        ));
        root.items[0].next_permissions = ferroan_types::PERM_MOVE;
        root.inventory_serial = Some(4);
        let mut child = part(Uuid::from_u128(1), group);
        child
            .items
            .push(row(Uuid::from_u128(7), Uuid::nil(), Uuid::nil()));
        let mut parts = [root, child];
        plan_deed(&mut parts, group);
        for part in &parts {
            assert_eq!(part.owner_id, group, "3624");
            assert_eq!(part.group_id, group, "the deed branch writes no group");
            assert_eq!(part.items[0].owner_id, group, "3640 through 251");
            assert_eq!(part.items[0].perms_mask, 0, "252 and 1828");
            assert_eq!(part.items[0].perms_granter, Uuid::nil(), "253 and 1829");
        }
        assert_eq!(
            parts[0].group_mask, 0,
            "5653 zeroes the group's mask on the fold"
        );
        assert_eq!(
            parts[0].items[0].current_permissions & ferroan_types::PERM_MOVE,
            ferroan_types::PERM_MOVE,
            "1823 narrows the item's current word by its next"
        );
        assert_eq!(
            parts[0].items[0].current_permissions & ferroan_types::PERM_TRANSFER,
            0,
            "and takes the transfer bit the next word does not carry"
        );
        assert_eq!(parts[0].inventory_serial, Some(5), "259 once");
        assert_eq!(
            parts[1].items[0].group_id,
            Uuid::nil(),
            "3640 moves the owner and no group, so a row the group never touched stays nil"
        );
    }
}
