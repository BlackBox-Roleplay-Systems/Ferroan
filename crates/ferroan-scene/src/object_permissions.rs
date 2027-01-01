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
// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Ported from PermissionsModule.cs and Scene.Permissions.cs at Tranquillity
// c401bceecd1684832ae8ba86a31b5ee01a4ded7b. Parcel flags and group powers
// follow ParcelManager.cs and GroupManager.cs at libopenmetaverse
// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b.
//
// CanControlPrimMedia, CanInteractWithPrimMedia, GenericPrimMediaPermission,
// IsGroupMember and CanSellObjectByUserID at Tranquillity
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
//
// CanResetScript, CanEditScript, CanViewScript and
// GetObjectItemPermissions at the same revision (Q846).
//
// CanEditNotecard (1443-1518) and the user-inventory arms of CanViewScript
// (2092-2126) and CanViewNotecard (2183-2201) at the same revision (Q939), as
// InventoryAccessModule.CanGetAgentInventoryItem (1343-1389) and
// LLClientView.HandleSimInventoryTransferRequestWithPermsCheck
// (10223-10332) reach them.

//! Scene permission decisions for building and inventory operations.

use ferroan_types::{PERM_ALL_EFFECTIVE, PERM_COPY, PERM_MODIFY, PERM_MOVE, PERM_TRANSFER};
use uuid::Uuid;

use crate::client_flags::{
    LinksetPermissions, OBJECT_MANIPULATE, OBJECT_SET_FOR_SALE, PartPermissions, PermissionMode,
    TargetPart, ViewerPermissions,
};
use crate::{objects::InventoryItem, parcels::Parcel};

const ALLOW_REZ: u64 = 1 << 25;
const CREATE_OBJECTS: u32 = 1 << 6;
const CREATE_GROUP_OBJECTS: u32 = 1 << 26;

/// `SaleType.Copy` (OpenMetaverse.Types/Enums.cs at libopenmetaverse
/// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b: Not 0, Original 1, Copy 2,
/// Contents 3). `CanSellObject` names this one value: a copy sale needs the
/// Copy owner mask, every other sale type does not.
const SALE_TYPE_COPY: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PresenceState {
    Active,
    Deleted,
    Missing,
}

/// The addressed part and the root of its linkset, resolved by the caller.
///
/// Both are [`TargetPart`]s and not parts: the contents door builds this
/// **before** the file's byte bound runs, so a target that held a
/// [`crate::ObjectPart`] would copy every inventory name and description in the
/// addressed part on every viewer's open, admitted or refused (Q856).
/// [`TargetPart`]'s own doc names the gates and the four scalars they read, which
/// is the whole of what this carries.
pub struct ActionTarget {
    pub root: TargetPart,
    pub part: TargetPart,
    pub masks: LinksetPermissions,
    pub attachment: bool,
    pub deleted: bool,
}

/// The four columns of one inventory item the item gates read, carried by value.
///
/// [`crate::StoredScene::with_task_inventory_source`] hands its inventory slice
/// by reference and requires the body to be pure, and every gate here reads the
/// same four words off one item: `OwnerID`, `CurrentPermissions`, `GroupID` and
/// `GroupPermissions` (`TaskInventoryItem` / `InventoryItemBase` at libopenmetaverse
/// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b). Copying those four is what
/// [`Self::can_edit_script_perms`] and [`Self::can_edit_notecard`] take, so a
/// refused open copies no inventory row — the cost Q856's review of 27 December
/// 2026 found in the contents door, which copied a whole part to answer one
/// viewer's request.
///
/// [`Self::item_mask`] and [`Self::can_edit_notecard`] read all four; the two
/// user-inventory view gates read one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemPerms {
    /// `ti.OwnerID`, against whose absence the group branch at
    /// `PermissionsModule.cs` 1491 turns.
    pub owner_id: Uuid,
    /// `ti.CurrentPermissions`, the mask the owner and the friend arm read.
    pub current_permissions: u32,
    /// `ti.GroupID`, zero for an item nobody owns a group with.
    pub group_id: Uuid,
    /// `ti.GroupPermissions`, the mask the group branch at 1506 reads.
    pub group_permissions: u32,
}

impl From<&InventoryItem> for ItemPerms {
    fn from(item: &InventoryItem) -> Self {
        Self {
            owner_id: item.owner_id,
            current_permissions: item.current_permissions,
            group_id: item.group_id,
            group_permissions: item.group_permissions,
        }
    }
}

/// Link, delink and the ById variants take their privileges from account and group
/// services. Client operations take the current presence's god and membership state.
#[derive(Clone, Copy)]
pub enum ObjectAction<'a> {
    Edit,
    Move,
    Delete,
    Take,
    TakeCopy,
    EditById,
    DeleteById,
    Link,
    Delink,
    /// Parcel at the source object's position (CanDuplicateObject).
    Duplicate(Option<&'a Parcel>),
    /// The packet's sale type (CanSellObject): the copy sale needs the Copy
    /// owner mask on top of Transfer; every other value does not.
    Sell(u8),
    /// The same decision asked about a user id rather than a presence
    /// (`CanSellObject(UUID, …)`, `Scene.Permissions.cs` 383-397 over
    /// `PermissionsModule.cs` 1891-1922): the administrator branch instead of
    /// the god one, the group service's powers instead of the client's
    /// membership cache, and no presence guard — the pin's UUID overload never
    /// looks at one. `LandObject.SellLandObjects` (1897) is its caller (Q713).
    SellById(u8),
}

/// Inputs resolved for one actor. Group service powers may differ from the client's
/// membership cache. The friendship lookup takes (grantee, owner), including the
/// object UUID in the three Pin8 TB96 paths.
pub struct ActionPermissions<'a> {
    pub agent: Uuid,
    pub is_god: bool,
    pub mode: PermissionMode,
    /// The client's membership cache for the **root's** group: the object-wide
    /// gates' group term, `SceneObjectGroup.GroupID` being
    /// `m_rootPart.GroupID` (`SceneObjectGroup.cs` 688–692 at Pin10) and read
    /// at `PermissionsModule.cs` 1020 and 1028.
    pub membership: Option<(Uuid, u64)>,
    /// The same cache for the **addressed part's** own group, which is
    /// per-part data and need not be the root's. `GenerateClientFlags` asks
    /// `GroupMemberPowers(task.GroupID, sp, ref powers)` (832) for the part it
    /// is given, and `CanChangeSelectedState` (Scene.Permissions.cs
    /// 453–457) gives it the selected part, so a child carrying another group
    /// is checked against that child's group and not the root's. Selection is
    /// the only reader; the object-wide gates keep [`Self::membership`], whose
    /// group the pin reads off the group rather than the part (Q876's fifth
    /// review finding).
    pub part_membership: Option<(Uuid, u64)>,
    pub presence: PresenceState,
    pub administrator: bool,
    /// The permissions console's forced result in bypass mode (initially true).
    pub bypass_value: bool,
    /// `m_allowedScriptEditors == UserSet.Administrators`
    /// (`PermissionsModule.cs` 102, 177-178), the region's
    /// `allowed_script_editors` key: true refuses an ordinary owner at
    /// [`Self::can_edit_script`] (1426-1427), the one gate that reads it. Every
    /// other gate here passes the region's default, false.
    pub script_editors_admins_only: bool,
    pub service_group_powers: &'a dyn Fn(Uuid) -> Option<u64>,
    pub friend_grant: &'a dyn Fn(Uuid, Uuid) -> bool,
}

impl ActionPermissions<'_> {
    /// Rez at the requested position. The land channel can return no parcel.
    pub fn can_rez(&self, parcel: Option<&Parcel>) -> bool {
        match self.mode {
            PermissionMode::NoModule => return true,
            PermissionMode::Bypass => return self.bypass_value,
            PermissionMode::Enforce => {}
        }
        let Some(parcel) = parcel else { return false };
        if parcel.owner == self.agent || parcel.flags & CREATE_OBJECTS != 0 || self.administrator {
            return true;
        }
        if parcel.group.is_nil() {
            return false;
        }
        if parcel.flags & CREATE_GROUP_OBJECTS != 0 {
            return (self.service_group_powers)(parcel.group).is_some();
        }
        parcel.group_owned
            && (self.service_group_powers)(parcel.group).is_some_and(|p| p & ALLOW_REZ != 0)
    }

    /// Selection uses the addressed part's viewer flags, including when no
    /// permission handler is installed.
    ///
    /// The flags read the addressed part's own group ([`Self::part_membership`]):
    /// `CanChangeSelectedState` hands `GenerateClientFlags` the selected part
    /// (Scene.Permissions.cs 453–457) and 832 asks the cache for `task.GroupID`,
    /// which is per-part data. A child carrying another group therefore answers
    /// for its own group, and a member of the root's group alone is refused the
    /// child as the pin refuses it (Q876's fifth review finding).
    pub fn can_select(&self, target: Option<&ActionTarget>) -> bool {
        target.is_some_and(|obj| {
            (self.mode == PermissionMode::NoModule || self.presence != PresenceState::Missing)
                && PartPermissions::new(obj.part, obj.masks, obj.attachment).selectable(
                    ViewerPermissions {
                        agent: self.agent,
                        is_god: self.is_god,
                        mode: self.mode,
                        membership: self.part_membership,
                        friend_grant_from: self
                            .has_friend_grant(self.agent, obj.part.owner_id)
                            .then_some(obj.part.owner_id),
                    },
                )
        })
    }

    /// The object-level half of `CanControlPrimMedia` (`PermissionsModule.cs`
    /// 2569–2599 at Pin10): `GetObjectPermissions(agentID, sog, false)` with
    /// the Modify bit. That call is the **UUID** overload (933–985), so its
    /// group term is the service read at 973 over
    /// `GroupMemberPowers(groupID, userID, …)` 546–560 and not the client's
    /// membership cache — `by_id` is what selects the slot, and a cache-only
    /// member of a group-shared face lost control here while the pin's own
    /// service answer said otherwise (Q876's fourth review finding). The lock
    /// is never stripped — the pin passes `denyOnLocked` false — and an
    /// administrator answers the pin's `IsAdministrator` arm (944) through
    /// `privileged`, as every other by-id gate does. The entry and face halves
    /// the pin runs first live in [`crate::media_write`], which asks this only
    /// for a stored entry, and the facade's no-handler answer (1287–1299) is
    /// [`crate::media_write::MediaGates`]' alone: the module's body never runs
    /// when none is installed.
    pub fn can_control_media(&self, target: &ActionTarget) -> bool {
        self.object_mask(target, true, self.administrator, false) & PERM_MODIFY != 0
    }

    /// `CanResetScript` (`PermissionsModule.cs` 2540–2553 at Pin10): the group
    /// has to resolve and `GetObjectPermissions(agentID, sog, false)` has to
    /// carry the Modify bit. The pin's third argument is `denyOnLocked` (933),
    /// and it is false here — a locked root strips nothing, unlike
    /// [`Self::can_edit_script`], whose `CanViewScript` passes true (2137) —
    /// and it reads no item permission at all, so a no-mod script inside a
    /// moddable object still resets. There is no administrator arm ahead of it
    /// either, unlike `CanViewScript` (2089–2090): the admin answers through
    /// `GetObjectPermissions`'s own `IsAdministrator` arm (944–950), which
    /// returns `AllEffective` because `locked` is false on that call. Its one
    /// caller is `Scene.PacketHandlers.cs` 480–491, which resolves the part
    /// first and returns without a trigger when the part is null.
    ///
    /// Ferroan's `by_id` is not the pin's `denyOnLocked`. It says which of the
    /// pin's two `GetObjectPermissions` overloads the call came through, and
    /// both script gates came through the user-id one (933), whose group slot is
    /// `GroupMemberPowers(groupID, userID, …)` over
    /// `GroupsModule.GetMembershipData` (546–560) — the group service, which
    /// `by_id: true` reads. The presence overload (987) is the one whose slot is
    /// the client's membership cache, and neither gate reaches it. The same
    /// reading [`Self::allows`] gives its `EditById` and `SellById` variants.
    ///
    /// The pin's two arms ahead of the mask come first, as [`Self::can_rez`]
    /// runs them (Q846's review FIX): `m_bypassPermissions` returns
    /// `m_bypassPermissionsValue` at 2543, before `GetGroupByPrim` and before
    /// `GetObjectPermissions`, and a region with no permissions module installed
    /// has no handler for the scene to consult, so `Scene.CanResetScript`
    /// (`Scene.Permissions.cs` 814–826) answers true. Ferroan's two modes are
    /// those two arms and [`PermissionMode::Enforce`] is the mask below.
    pub fn can_reset_script(&self, target: &ActionTarget) -> bool {
        match self.mode {
            PermissionMode::NoModule => return true,
            PermissionMode::Bypass => return self.bypass_value,
            PermissionMode::Enforce => {}
        }
        self.object_mask(target, true, self.administrator, false) & PERM_MODIFY != 0
    }

    /// `CanEditScript` (`PermissionsModule.cs` 1421–1433 at Pin10) over
    /// `CanViewScript`'s prim-inventory branch (2083–2164): an administrator
    /// answers, then the object's Modify mask with the lock honoured
    /// (`denyOnLocked` true at 2137), then the item's own Modify and Copy
    /// bits (2149–2160).
    ///
    /// The pin's two arms ahead of them come first, as [`Self::can_reset_script`]
    /// gives for the reset (Q846's review FIX): `m_bypassPermissions` returns
    /// `m_bypassPermissionsValue` at 1424, and a region with no permissions
    /// module installed has no handler for the scene to consult, so
    /// `Scene.CanEditScript` (`Scene.Permissions.cs` 675–687, true at 686)
    /// answers true.
    ///
    /// `CanEditScript`'s own `allowed_script_editors` rule (1426–1427) runs in
    /// the pin's place, ahead of the masks and behind the two arms above:
    /// `m_allowedScriptEditors` starts at `UserSet.All` (102), only the
    /// `allowed_script_editors` key moves it (177–178), and the rule refuses
    /// anyone the module does not regard as an administrator when it reads
    /// `Administrators`. [`Self::script_editors_admins_only`] is that value,
    /// which `crates/ferroan-region/src/config.rs` reads from the key with the
    /// pin's `gods` alias (590–593) and its case-insensitive parse (598) — which
    /// takes a decimal integer as well as a name, so `1` and `01` are
    /// `Administrators` and `2` is not — and the region installs on the scene
    /// once at startup (Q846). An ordinary
    /// owner of a modifiable object holding a copyable, modifiable script is
    /// refused under it, which is what the rule is for; an administrator passes
    /// it and then answers through the arm below, as 1426–1427 falls through to
    /// `CanViewScript`'s administrator branch (944–950).
    ///
    /// The sibling key `allowed_script_creators` (175–176) is read, but by no
    /// object-permission gate: it moves `m_allowedScriptCreators`, which only
    /// `CanCreateUserInventory` (2478–2488) tests, and that is the inventory
    /// create's and the link's gate over in `ferroan-region`
    /// (`create_gate_admits` and `perform_link`), not this one — Q911 finding 2
    /// put it on the create's call site. The `GrantLSL` compile gate (185–194,
    /// read by `CanCompileScript` 2555–2566) is read by no Ferroan gate at all,
    /// and [docs/found/Q846.md](../../../docs/found/Q846.md) records that.
    ///
    /// The item is `None` where the pin's `GetInventoryItem(script)` answers
    /// null (2141–2143), which refuses. The user-inventory branch (2092–2126)
    /// is not here: the viewer's checkbox and reset always name a prim, and
    /// `Scene.SetScriptRunning` (3561–3574) passes the packet's object id
    /// straight through.
    pub fn can_edit_script(&self, target: &ActionTarget, item: Option<&InventoryItem>) -> bool {
        let item = item.map(ItemPerms::from);
        self.can_edit_script_perms(target, item.as_ref())
    }

    /// [`Self::can_edit_script`] over an item's four columns by value (Q939).
    ///
    /// The transfer door resolves a task item through
    /// [`crate::StoredScene::with_task_inventory_source`], which hands the slice
    /// by reference and requires its body to be pure, and the gate behind it
    /// reads four words off one item — the owner, the current mask, the group and
    /// the group's mask. Handing it the [`ItemPerms`] those four words make
    /// keeps the door from copying an inventory row to ask a question about it,
    /// the cost Q856's review of 27 December 2026 found in the contents door.
    pub fn can_edit_script_perms(&self, target: &ActionTarget, item: Option<&ItemPerms>) -> bool {
        match self.mode {
            PermissionMode::NoModule => return true,
            PermissionMode::Bypass => return self.bypass_value,
            PermissionMode::Enforce => {}
        }
        // `if (m_allowedScriptEditors == UserSet.Administrators &&
        // !IsAdministrator(userID)) return false;` (1426–1427), ahead of the
        // masks the pin reaches through `CanViewScript` (1432).
        if self.script_editors_admins_only && !self.administrator {
            return false;
        }
        if self.administrator {
            return true;
        }
        if self.object_mask(target, true, false, true) & PERM_MODIFY == 0 {
            return false;
        }
        let Some(item) = item else { return false };
        let mask = self.item_mask(item);
        mask & (PERM_MODIFY | PERM_COPY) == PERM_MODIFY | PERM_COPY
    }

    /// `CanEditNotecard` (`PermissionsModule.cs` 1443–1518 at Pin10) over
    /// `GetObjectPermissions(user, sog, true)` (933–985) and the item's own two
    /// masks, reached from `HandleSimInventoryTransferRequestWithPermsCheck`
    /// (`LLClientView.cs` 10263–10266 at Pin10) when the task item is a
    /// notecard.
    ///
    /// Three differences from [`Self::can_edit_script`] are the pin's and not
    /// omissions. There is **no** `allowed_script_editors` arm: the key is read
    /// at 1426–1427 of `CanEditScript` alone. There is **no** administrator arm
    /// of its own either, so an administrator answers through
    /// `GetObjectPermissions`'s `IsAdministrator` branch (944–950) — which is
    /// why `privileged` carries [`Self::administrator`] here and `false` in the
    /// script gate, whose own arm at 2089–2090 has already answered by then.
    /// And the item's masks are read **directly** — `ti.CurrentPermissions` and
    /// `ti.GroupPermissions` — not through `GetObjectItemPermissions`
    /// (1042–1068), which the script path reaches and this one does not.
    ///
    /// `denyOnLocked` is true, as `CanViewScript` passes it (2137) and
    /// `CanEditNotecard` passes it (1483).
    ///
    /// The user-inventory branch (1448–1471) is not here: this row's caller
    /// always names a prim, the zero task id taking the other door
    /// (`InventoryAccessModule.CanGetAgentInventoryItem` 1343–1389), whose own
    /// view gates [`Self::can_view_script_in_inventory`] and
    /// [`Self::can_view_notecard_in_inventory`] port.
    pub fn can_edit_notecard(&self, target: &ActionTarget, item: Option<&ItemPerms>) -> bool {
        match self.mode {
            PermissionMode::NoModule => return true,
            PermissionMode::Bypass => return self.bypass_value,
            PermissionMode::Enforce => {}
        }
        // 1483–1485: `GetObjectPermissions(user, sog, true)` with the Modify
        // bit, and a null part or parent group (1475–1480) has already answered
        // false in the caller, which resolves both before it reaches here.
        if self.object_mask(target, true, self.administrator, true) & PERM_MODIFY == 0 {
            return false;
        }
        // 1487–1489: `part.Inventory.GetInventoryItem(notecard)` answering null.
        let Some(item) = item else { return false };
        if item.owner_id != self.agent {
            // 1491–1510: the group's own path. `ti.GroupID.IsZero()` answers
            // false, so does a user the group service does not know; a group
            // that owns the item itself and holds ObjectManipulate answers on
            // the item's own mask, and everyone else on the group's.
            if item.group_id.is_nil() {
                return false;
            }
            let Some(powers) = self.member_powers(item.group_id, true) else {
                return false;
            };
            if item.group_id == item.owner_id
                && powers & OBJECT_MANIPULATE != 0
                && item.current_permissions & (PERM_MODIFY | PERM_COPY) == PERM_MODIFY | PERM_COPY
            {
                return true;
            }
            return item.group_permissions & (PERM_MODIFY | PERM_COPY) == PERM_MODIFY | PERM_COPY;
        }
        // 1512–1515: "Require full perms".
        item.current_permissions & (PERM_MODIFY | PERM_COPY) == PERM_MODIFY | PERM_COPY
    }

    /// `CanViewScript`'s user-inventory branch (2092–2126 at Pin10) as
    /// `InventoryAccessModule.CanGetAgentInventoryItem` (1362–1369) reaches it
    /// with `objectID` zero (Q939): the bypass value, then an administrator,
    /// then the item's own Modify and Copy bits.
    ///
    /// The library fallback the branch tries between the administrator and the
    /// mask (2096–2102) is **not** here, and it is not unported: this function is
    /// handed the item's four permission columns and nothing says which store
    /// they came from, and a library row never reaches it at all. The region's
    /// library is in-process, so the read that answers "Implicitly readable" runs
    /// on the region's transfer worker beside the inventory read it follows
    /// (`crates/ferroan-region/src/asset_transfer_drive.rs`, `fetch_item`), and
    /// the frame's gate admits the row on `TransferItem::library` before it builds
    /// an `ItemPerms`. The prim-inventory branch
    /// (2127–2161) is [`Self::can_edit_script_perms`], the same body behind
    /// `CanEditScript`'s fall-through (1432).
    pub fn can_view_script_in_inventory(&self, item: &ItemPerms) -> bool {
        self.can_view_in_inventory(item, PERM_MODIFY | PERM_COPY)
    }

    /// `CanViewNotecard`'s user-inventory branch (2183–2201 at Pin10), reached
    /// the same way (1370–1377) and for the same reason. The mask differs:
    /// "Notecards are always readable unless no copy", so Copy alone decides
    /// where a script needs Modify and Copy.
    pub fn can_view_notecard_in_inventory(&self, item: &ItemPerms) -> bool {
        self.can_view_in_inventory(item, PERM_COPY)
    }

    /// The two view gates' shared body: the module's two arms ahead of the mask,
    /// then `CurrentPermissions` against `mask`. Both read the same item the
    /// caller already resolved, so the second `GetItem` the pin makes here
    /// (2095, 2186) is not repeated.
    fn can_view_in_inventory(&self, item: &ItemPerms, mask: u32) -> bool {
        match self.mode {
            PermissionMode::NoModule => return true,
            PermissionMode::Bypass => return self.bypass_value,
            PermissionMode::Enforce => {}
        }
        // "A god is a god is a god" (2089–2090, 2180–2181).
        if self.administrator {
            return true;
        }
        item.current_permissions & mask == mask
    }

    /// `CanCreateObjectInventory` (`PermissionsModule.cs` 2445–2470 at Pin10
    /// `7dbaf74dd6`), the gate the viewer's "New Script" act runs
    /// (`Scene.Inventory.cs` 2680, over the scene's handler fan-out at
    /// `Scene.Permissions.cs` 1086–1098): a presence has to exist, the object
    /// has to resolve, `GetObjectPermissions(agentID, sog, true)` has to carry
    /// Modify, and an LSL item has to survive the region's script-creator
    /// setting.
    ///
    /// All four of the pin's arms are here. The bypass arm and the
    /// handler-less region's true answer are [`PermissionMode`]'s two, as
    /// [`Self::can_reset_script`] explains for the reset. `GetScenePresence`
    /// answering null (2450–2453) is the `Missing` presence, and it comes
    /// **before** the object: a caller with no presence is refused whatever
    /// it named, which is the one arm every `by_id` action inside [`Self::allows`]
    /// skips and why this gate is a method and not an `ObjectAction` variant.
    /// `GetGroupByPrim` answering null (2455–2457) is the caller's `None`
    /// target. The mask (2459–2461) is the user-id overload at 933 with
    /// `denyOnLocked` **true**, so a locked root strips Modify here as it does
    /// for [`Self::can_edit_script`] and not for [`Self::can_control_media`],
    /// whose pin passes false.
    ///
    /// The fourth is `(int)InventoryType.LSL == invType` opening
    /// `m_allowedScriptCreators == UserSet.Administrators` (2463–2467), and it
    /// is read **after** the mask, which is the pin's own order and the order
    /// of the two arguments below: a caller the mask refuses is answered
    /// without the setting being consulted, and only a caller the mask admits
    /// reaches it. The setting is an argument and not a field of
    /// [`ActionPermissions`] because the request supplies the item type beside
    /// it — the pin's signature is `(int invType, UUID objectID, UUID userID)`
    /// — and because this is the only gate in the file that reads it:
    /// `inv_type` is the packet's own (`LLClientView.cs` 10676,
    /// `InvType = rezScriptx.InventoryBlock.InvType`, carried on
    /// [`crate::rez_script::RezScriptJob::inv_type`]) and the flag is the
    /// region's `allowed_script_creators` key
    /// (`PermissionsModule.cs` 175–176), the same `UserSet` (70–74) and the same
    /// `ParseUserSetConfigSetting` (583–610) `allowed_script_editors` goes
    /// through, with [`crate::INV_TYPE_LSL`] the value 2463 compares against.
    ///
    /// The pin's own last line is `return true;` (2470), and it is the
    /// fall-through rather than a fifth door: all four arms above refuse, so a
    /// request that clears them is allowed. A body that ended on the clause
    /// instead would answer the fourth arm's condition for every request and
    /// refuse each act this region permits.
    ///
    /// The clause is ported as the pin has it and **not** as its sibling has
    /// it. 2465 tests the setting and nothing else, while
    /// `CanCreateUserInventory` (2483–2485) adds `&& !IsAdministrator(userID)`,
    /// so an administrator is refused here exactly as an ordinary owner is. That
    /// is the defect
    /// [docs/tranquillity-bugs/can-create-object-inventory-refuses-administrators.md]
    /// records, and it is reproduced rather than repaired: AGENTS.md section 1
    /// makes a behaviour change its own documented decision and not something a
    /// porting row takes in passing, the door that carries the exemption is not
    /// ported, and the recording this gate answers comes from the pinned module
    /// itself, which refuses an administrator too.
    ///
    /// [docs/tranquillity-bugs/can-create-object-inventory-refuses-administrators.md]: ../../../docs/tranquillity-bugs/can-create-object-inventory-refuses-administrators.md
    pub fn can_create_object_inventory(
        &self,
        target: &ActionTarget,
        inv_type: i32,
        script_creators_admins_only: bool,
    ) -> bool {
        match self.mode {
            PermissionMode::NoModule => return true,
            PermissionMode::Bypass => return self.bypass_value,
            PermissionMode::Enforce => {}
        }
        if self.presence == PresenceState::Missing {
            return false;
        }
        if self.object_mask(target, true, self.administrator, true) & PERM_MODIFY == 0 {
            return false;
        }
        // `if ((int)InventoryType.LSL == invType) { if
        // (m_allowedScriptCreators == UserSet.Administrators) return false; }`
        // (2463–2467), and no `IsAdministrator` beside it as 2484 has. The
        // method's own last arm is `return true;` (2470): every door above it
        // is a refusal, so a request that clears all four is allowed.
        if inv_type == crate::INV_TYPE_LSL && script_creators_admins_only {
            return false;
        }
        true
    }

    /// `GetObjectItemPermissions(userID, ti)` (`PermissionsModule.cs`
    /// 1042–1068 at Pin10): the item's own mask for its owner and for a
    /// friend, every bit for an administrator, and for a group member the
    /// group's mask — or the owner's under ObjectManipulate when the group
    /// owns the item itself. Nobody else gets nothing. The presence overload
    /// (1070) is not here: both callers reach this one through a UUID.
    ///
    /// The group slot reads the group service, `by_id: true`, for the reason
    /// [`Self::can_reset_script`] gives: the pin's `GroupMemberPowers(ti.GroupID,
    /// userID, ref powers)` (1053) is the user-id overload over
    /// `GroupsModule.GetMembershipData` (546–560), and the presence overload's
    /// client-cache slot (562–574) is not what either caller reaches. Ferroan
    /// wires no friend grant, so the third arm is dead here as the
    /// `friend_grant: &no_friend_grant` every by-id gate passes makes it.
    fn item_mask(&self, item: &ItemPerms) -> u32 {
        if item.owner_id == self.agent {
            return item.current_permissions;
        }
        if self.administrator {
            return PERM_ALL_EFFECTIVE;
        }
        if self.has_friend_grant(self.agent, item.owner_id) {
            return item.current_permissions;
        }
        if !item.group_id.is_nil()
            && let Some(powers) = self.member_powers(item.group_id, true)
        {
            if item.group_id == item.owner_id && powers & OBJECT_MANIPULATE != 0 {
                return item.current_permissions;
            }
            return item.group_permissions;
        }
        0
    }

    /// `IsGroupMember(groupID, agentID, 0)` (`PermissionsModule.cs`
    /// 530–543 at Pin10) as `GenericPrimMediaPermission` (2641–2646) asks
    /// it: with a powers argument of 0 the pin's second clause
    /// `(gmd.GroupPowers & 0) == 0` is true for any membership data, so any
    /// membership in the group answers. The pin asks it with the addressed
    /// part's `GroupID` (2644), which is per-part data — an archive item or
    /// a rez sets it on the part itself — and need not be the root's.
    ///
    /// The source is the **service** and only the service: 535 reads
    /// `GroupsModule.GetMembershipData(groupID, userID)`, which is the same
    /// call the UUID overload makes at 973, and the client's membership cache
    /// (`client.IsGroupMember` 569) is never consulted on this path. Reading
    /// either slot answered, which let the cache's root-group slice stand in
    /// for a part whose group differs (Q876's fourth review finding); the
    /// wired `membership` holds the root's group and nothing else, so a
    /// member of the addressed part's group was refused here while the pin's
    /// service answer admitted them. No other gate calls this method, so they
    /// keep the slot their own pin text reads.
    pub fn is_group_member(&self, group: Uuid) -> bool {
        self.member_powers(group, true).is_some()
    }

    /// An unresolved object is passed as None. The scene's null/deleted guards
    /// run at different points for UUID and live-client calls.
    pub fn allows(&self, action: ObjectAction<'_>, target: Option<&ActionTarget>) -> bool {
        use ObjectAction::*;
        if self.mode == PermissionMode::NoModule {
            return true;
        }
        let by_id = matches!(action, EditById | DeleteById | Link | Delink | SellById(_));
        let bypass = self.mode == PermissionMode::Bypass;
        if by_id && bypass {
            return self.bypass_value;
        }
        let Some(obj) = target else { return false };
        if !by_id {
            if self.presence == PresenceState::Missing {
                return false;
            }
            if obj.deleted || self.presence == PresenceState::Deleted {
                return bypass && self.bypass_value && !matches!(action, Move | Duplicate(_));
            }
        }
        let own = obj.root.owner_id == self.agent;
        if bypass {
            return self.bypass_value && !(matches!(action, Move) && obj.attachment && !own);
        }
        let privileged = if by_id {
            self.administrator
        } else {
            self.is_god
        };
        let mask = || self.object_mask(obj, by_id, privileged, !matches!(action, Duplicate(_)));
        match action {
            Delete | DeleteById | Take => {
                if obj.attachment {
                    return false;
                }
                if own || privileged {
                    return true;
                }
                if matches!(action, Take) && obj.masks.effective_owner & PERM_TRANSFER == 0 {
                    return false;
                }
                // TB96: the UUID overload asks about the addressed part. The two
                // presence overloads ask about the linkset root, even on a child.
                let grantee = if by_id { obj.part.uuid } else { obj.root.uuid };
                self.has_friend_grant(grantee, obj.root.owner_id)
                    || self
                        .member_powers(obj.root.group_id, by_id)
                        .is_some_and(|p| {
                            (obj.root.group_id == obj.root.owner_id && p & OBJECT_MANIPULATE != 0)
                                || obj.masks.group & PERM_MODIFY != 0
                        })
            }
            Move => mask() & PERM_MOVE != 0,
            TakeCopy => (!obj.attachment || privileged) && can_copy(mask(), own),
            Duplicate(parcel) => can_copy(mask(), own) && self.can_rez(parcel),
            Edit | EditById | Link | Delink => mask() & PERM_MODIFY != 0,
            // `CanSellObject` (PermissionsModule.cs 1924–1963 for the
            // presence overload, 1891–1922 for the user id one): the nil
            // actor's refusal runs ahead of the attachment refusal (1896
            // ahead of 1900), the attachment refusal before god, the owner
            // masks before the owner, and only a deeded group's members
            // reach the power check. The masks are the group's effective
            // owner perms, which `obj.masks.effective_owner` aggregates the
            // way the pin does. The two overloads share this body, and
            // `by_id` is what tells them apart: the nil guard, and the
            // group slot's source — the group service for the user id one
            // (1921's `IsGroupMember` over `GroupsModule.GetMembershipData`,
            // 530–541), the client's membership cache for the presence one
            // (1955's `GroupMemberPowers(groupID, sp, …)`).
            Sell(sale_type) | SellById(sale_type) => {
                // The user id overload refuses a nil actor before every check
                // below (`userID.IsZero()` at 1896, ahead of the attachment
                // refusal at 1900 and the administrator at 1903); the
                // presence overload takes a presence and carries no such
                // term, so the guard is the by-id one's alone.
                if by_id && self.agent.is_nil() {
                    return false;
                }
                if obj.attachment {
                    return false;
                }
                if privileged {
                    return true;
                }
                let perms = obj.masks.effective_owner;
                if perms & PERM_TRANSFER == 0 {
                    return false;
                }
                if sale_type == SALE_TYPE_COPY && perms & PERM_COPY == 0 {
                    return false;
                }
                if own {
                    return true;
                }
                if obj.root.group_id.is_nil() || obj.root.owner_id != obj.root.group_id {
                    return false;
                }
                self.member_powers(obj.root.group_id, by_id)
                    .is_some_and(|powers| powers & OBJECT_SET_FOR_SALE != 0)
            }
        }
    }

    fn has_friend_grant(&self, grantee: Uuid, owner: Uuid) -> bool {
        !grantee.is_nil() && (self.friend_grant)(grantee, owner)
    }

    fn member_powers(&self, group: Uuid, by_id: bool) -> Option<u64> {
        if group.is_nil() {
            None
        } else if by_id {
            (self.service_group_powers)(group)
        } else {
            self.membership
                .filter(|(id, _)| *id == group)
                .map(|(_, powers)| powers)
        }
    }

    fn object_mask(
        &self,
        obj: &ActionTarget,
        by_id: bool,
        privileged: bool,
        honor_lock: bool,
    ) -> u32 {
        let own = obj.root.owner_id == self.agent;
        let mut mask = if privileged {
            PERM_ALL_EFFECTIVE
        } else if own {
            obj.masks.effective_owner
        } else if obj.attachment {
            0
        } else {
            let deeded = obj.root.owner_id == obj.root.group_id;
            let owner = obj.masks.effective_owner;
            let transferable_owner = if owner & PERM_TRANSFER == 0 {
                owner & !PERM_COPY
            } else {
                owner
            };
            if !deeded && self.has_friend_grant(self.agent, obj.root.owner_id) {
                transferable_owner
            } else {
                match self.member_powers(obj.root.group_id, by_id) {
                    Some(p) if deeded && p & OBJECT_MANIPULATE != 0 => transferable_owner,
                    Some(_) => obj.masks.group_or_everyone,
                    None => obj.masks.everyone,
                }
            }
        };
        if honor_lock && !obj.masks.unlocked && (!privileged || own) {
            mask &= !(PERM_MODIFY | PERM_MOVE);
        }
        mask
    }
}

fn can_copy(mask: u32, own: bool) -> bool {
    mask & PERM_COPY != 0 && (own || mask & PERM_TRANSFER != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ObjectPart;

    fn no_service_powers(_: Uuid) -> Option<u64> {
        None
    }

    fn no_friend(_: Uuid, _: Uuid) -> bool {
        false
    }

    /// An actor whose group-service slot answers `service` and whose client
    /// cache holds nothing.
    fn actor_with_service<'a>(
        service: &'a (dyn Fn(Uuid) -> Option<u64> + 'a),
    ) -> ActionPermissions<'a> {
        ActionPermissions {
            script_editors_admins_only: false,
            agent: Uuid::from_u128(1),
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: None,
            part_membership: None,
            presence: PresenceState::Active,
            administrator: false,
            bypass_value: true,
            service_group_powers: service,
            friend_grant: &no_friend,
        }
    }

    /// `IsGroupMember(groupID, agentID, 0)` (`PermissionsModule.cs` 530–543)
    /// as `GenericPrimMediaPermission` (2641–2646) asks it: with a powers
    /// argument of 0 the pin's `(gmd.GroupPowers & 0) == 0` clause holds for
    /// any membership data, so any membership in the group answers — a zero
    /// powers value included — while no membership, another group's
    /// membership and the nil group answer nothing. The oracle records no
    /// group-bit row (its `DefaultPermissionsModule` has a null
    /// `GroupsModule`, docs/found/Q609.md), so this and the frame's
    /// group-navigate test carry the bit.
    #[test]
    fn is_group_member_answers_any_membership_in_the_group() {
        let group = Uuid::from_u128(2);
        let other = Uuid::from_u128(3);
        let zero = |asked: Uuid| (asked == group).then_some(0);
        let powers = |asked: Uuid| (asked == group).then_some(1 << 25);
        let none = |_asked: Uuid| None;
        let elsewhere = |asked: Uuid| (asked == other).then_some(1);
        assert!(actor_with_service(&zero).is_group_member(group));
        assert!(actor_with_service(&powers).is_group_member(group));
        assert!(!actor_with_service(&none).is_group_member(group));
        assert!(!actor_with_service(&elsewhere).is_group_member(group));
        assert!(!actor_with_service(&zero).is_group_member(Uuid::nil()));
    }

    /// The media gate's group arm reads the addressed part's group
    /// (`GenericPrimMediaPermission` 2644), which can differ from the root's,
    /// and it reads the **service** for it: 535 is
    /// `GroupsModule.GetMembershipData`, the same call the UUID overload makes
    /// at 973, and the client's membership cache (569) is never consulted on
    /// this path. The wired `membership` holds the root's group alone, so an
    /// arm that read the cache refused a member of the part's group the pin
    /// admits, and one that read either slot answered a member of the root's
    /// group the pin refuses (Q876's fourth review finding).
    #[test]
    fn is_group_member_reads_the_service_for_the_addressed_part_group() {
        let root_group = Uuid::from_u128(2);
        let part_group = Uuid::from_u128(3);
        let stranger = Uuid::from_u128(4);
        let service = |group: Uuid| (group == part_group).then_some(1 << 25);
        let actor = ActionPermissions {
            script_editors_admins_only: false,
            agent: Uuid::from_u128(1),
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: Some((root_group, 1 << 25)),
            part_membership: None,
            presence: PresenceState::Active,
            administrator: false,
            bypass_value: true,
            service_group_powers: &service,
            friend_grant: &no_friend,
        };
        assert!(actor.is_group_member(part_group));
        assert!(
            !actor.is_group_member(root_group),
            "the wired cache holds the root's group and is not this path's source"
        );
        assert!(!actor.is_group_member(stranger));
        assert!(!actor.is_group_member(Uuid::nil()));
    }

    /// The sell arm's group branch reads each overload's own slot: the user
    /// id one asks `IsGroupMember(sog.GroupID, userID, ObjectSetForSale)`
    /// (PermissionsModule.cs 1921), and `IsGroupMember` (530-541) reads
    /// `GroupsModule.GetMembershipData` — the group service the frame wires
    /// to `service_group_powers` — while the presence one reads the seller's
    /// client cache through `GroupMemberPowers(groupID, sp, …)` (1955), the
    /// `membership` slot. The land sale is the user id one (LandObject.cs
    /// 1897 over Scene.Permissions.cs 383-397), and its actor is the parcel's
    /// previous owner, who need not be present: an arm that read the cache
    /// for both refuses every deeded object on that path, and an arm that
    /// read the service for both would answer a presence whose cache the
    /// login never filled. Each wiring below holds the sale power in exactly
    /// one slot, and each overload answers exactly the wiring its own pin
    /// text reads.
    #[test]
    fn the_sell_arms_read_their_own_group_slot() {
        let group = Uuid::from_u128(2);
        let seller = Uuid::from_u128(1);
        let mut root = crate::xml::blank_part();
        // Deeded: OwnerID equal to GroupID (1917-1919), transferable masks.
        root.owner_id = group;
        root.group_id = group;
        root.base_mask = PERM_ALL_EFFECTIVE;
        root.owner_mask = PERM_ALL_EFFECTIVE;
        let masks = LinksetPermissions::from_parts(&root, &[]);
        let target = ActionTarget {
            root: (&root).into(),
            part: (&root).into(),
            masks,
            attachment: false,
            deleted: false,
        };
        let service = |asked: Uuid| (asked == group).then_some(OBJECT_SET_FOR_SALE);
        let service_actor = ActionPermissions {
            script_editors_admins_only: false,
            agent: seller,
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: None,
            part_membership: None,
            presence: PresenceState::Active,
            administrator: false,
            bypass_value: true,
            service_group_powers: &service,
            friend_grant: &no_friend,
        };
        let cache_actor = ActionPermissions {
            script_editors_admins_only: false,
            agent: seller,
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: Some((group, OBJECT_SET_FOR_SALE)),
            part_membership: None,
            presence: PresenceState::Active,
            administrator: false,
            bypass_value: true,
            service_group_powers: &no_service_powers,
            friend_grant: &no_friend,
        };
        // The service slot answers the by-id ask and not the presence one.
        assert!(
            service_actor.allows(
                ObjectAction::SellById(crate::buy::SALE_TYPE_ORIGINAL),
                Some(&target)
            ),
            "1921 reads the group service for the user id overload"
        );
        assert!(
            !service_actor.allows(
                ObjectAction::Sell(crate::buy::SALE_TYPE_ORIGINAL),
                Some(&target)
            ),
            "the presence overload's slot is the cache, and the cache is empty here"
        );
        // The cache slot answers the reverse.
        assert!(
            cache_actor.allows(
                ObjectAction::Sell(crate::buy::SALE_TYPE_ORIGINAL),
                Some(&target)
            ),
            "1955 reads the presence's cache for the presence overload"
        );
        assert!(
            !cache_actor.allows(
                ObjectAction::SellById(crate::buy::SALE_TYPE_ORIGINAL),
                Some(&target)
            ),
            "the user id overload's slot is the service, and the service is empty here"
        );
    }

    /// The user id overload refuses a nil actor ahead of every check — 1896's
    /// `userID.IsZero()`, before the attachment refusal (1900) and the
    /// administrator answer (1903) — so a parcel whose previous owner is the
    /// nil UUID sells nothing, not even a nil-owned transferable object the
    /// owner comparison alone would admit (1914). The presence overload takes
    /// a presence and carries no such term, and the guard is gated on `by_id`
    /// so that one keeps its answer.
    #[test]
    fn the_sell_by_id_arm_refuses_a_nil_actor() {
        let mut root = crate::xml::blank_part();
        root.owner_id = Uuid::nil();
        root.base_mask = PERM_ALL_EFFECTIVE;
        root.owner_mask = PERM_ALL_EFFECTIVE;
        let masks = LinksetPermissions::from_parts(&root, &[]);
        let target = ActionTarget {
            root: (&root).into(),
            part: (&root).into(),
            masks,
            attachment: false,
            deleted: false,
        };
        let actor = ActionPermissions {
            script_editors_admins_only: false,
            agent: Uuid::nil(),
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: None,
            part_membership: None,
            presence: PresenceState::Missing,
            administrator: false,
            bypass_value: true,
            service_group_powers: &no_service_powers,
            friend_grant: &no_friend,
        };
        // `own` would be true — the nil actor equals the nil owner — and the
        // pin still sells nothing: 1896 answers first.
        assert!(
            !actor.allows(
                ObjectAction::SellById(crate::buy::SALE_TYPE_ORIGINAL),
                Some(&target)
            ),
            "1896 refuses the nil actor before the owner comparison at 1914"
        );
    }

    /// `CanControlPrimMedia`'s group term is the UUID overload's service read
    /// (Q876's fourth review finding): 2569–2599 asks
    /// `GetObjectPermissions(agentID, sog, false)`, which is the overload at
    /// 933–985, and its group term is `GroupMemberPowers(groupID, userID, …)`
    /// 546–560 over `GroupsModule.GetMembershipData` 552 — not the client's
    /// membership cache, which only the presence overload reads at 1028. So a
    /// service member of a group-shared face keeps control while the pin's own
    /// answer says so, and the cache alone does not answer it.
    ///
    /// The masks carry the Modify bit in the group column and not the everyone
    /// one, so the `Some(_)` arm of [`Self::object_mask`] admits and the `None`
    /// arm does not, and each actor below holds that power in exactly one slot.
    #[test]
    fn can_control_media_reads_the_group_service() {
        let group = Uuid::from_u128(2);
        let owner = Uuid::from_u128(9);
        let mut root = crate::xml::blank_part();
        // Neither deeded (356) nor the actor's own (348): the group arms decide.
        root.owner_id = owner;
        root.group_id = group;
        root.base_mask = PERM_ALL_EFFECTIVE;
        root.owner_mask = PERM_MODIFY;
        root.group_mask = PERM_MODIFY;
        let masks = LinksetPermissions::from_parts(&root, &[]);
        assert!(
            masks.group_or_everyone & PERM_MODIFY != 0,
            "the group column carries Modify"
        );
        assert!(
            masks.everyone & PERM_MODIFY == 0,
            "the everyone column carries none, so the None arm refuses"
        );
        let target = ActionTarget {
            root: (&root).into(),
            part: (&root).into(),
            masks,
            attachment: false,
            deleted: false,
        };
        let service = |asked: Uuid| (asked == group).then_some(OBJECT_MANIPULATE);
        let service_actor = ActionPermissions {
            agent: Uuid::from_u128(1),
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: None,
            part_membership: None,
            presence: PresenceState::Active,
            administrator: false,
            bypass_value: true,
            script_editors_admins_only: false,
            service_group_powers: &service,
            friend_grant: &no_friend,
        };
        let cache_actor = ActionPermissions {
            agent: Uuid::from_u128(1),
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: Some((group, OBJECT_MANIPULATE)),
            part_membership: None,
            presence: PresenceState::Active,
            administrator: false,
            bypass_value: true,
            script_editors_admins_only: false,
            service_group_powers: &no_service_powers,
            friend_grant: &no_friend,
        };
        assert!(
            service_actor.can_control_media(&target),
            "973 asks the service and the service answers the group"
        );
        assert!(
            !cache_actor.can_control_media(&target),
            "the client's cache is not this path's source"
        );
    }

    // ---- Q846's two script gates -----------------------------------------

    /// The agent the viewer's checkbox and reset belong to, the owner the object
    /// and its script belong to, and the group both read. Each test turns the
    /// three into `Uuid`s once, because a mask helper takes ids and not words.
    const SCRIPT_AGENT: u128 = 1;
    const SCRIPT_OTHER: u128 = 10;
    const SCRIPT_GROUP: u128 = 2;

    /// The actor the two gates run as, wired the way the frame's own by-id gates
    /// wire one (`Scene::allows_by_id`, frame.rs 37999–38015): a single agent,
    /// `Enforce`, no friend grant — Ferroan wires none, as [`no_friend`] says —
    /// and the group service the frame fills from the agent's login groups. That
    /// service is what the pin's user-id `GetObjectPermissions`
    /// (PermissionsModule.cs 933) reads through `GroupMemberPowers(groupID,
    /// userID, …)` (546–560) and `GetObjectItemPermissions` (1053) reads the same
    /// way, so `membership` — the presence overload's client cache (987,
    /// 562–574) — stays `None` here and an arm that read it would refuse every
    /// group case below.
    fn script_actor<'a>(
        powers: &'a dyn Fn(Uuid) -> Option<u64>,
        agent: Uuid,
        administrator: bool,
    ) -> ActionPermissions<'a> {
        ActionPermissions {
            script_editors_admins_only: false,
            agent,
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: None,
            part_membership: None,
            presence: PresenceState::Active,
            administrator,
            bypass_value: true,
            service_group_powers: powers,
            friend_grant: &no_friend,
        }
    }

    /// One prim as the two gates see it: whose it is, what group it belongs to,
    /// and the three masks. `base_mask` is what the object may give at all
    /// (client_flags.rs 137) and `owner_mask` the owner's own bits; the Move bit
    /// of `owner_mask` is also the lock, because `unlocked` (150) reads it and
    /// `object_mask`'s `honor_lock` arm (436–438) strips Modify and Move when it
    /// is off. `everyone_mask` stays zero, which is the shipped stance for a
    /// non-deeded object and keeps the public slot out of every case below.
    fn script_root(
        owner: Uuid,
        group: Uuid,
        base: u32,
        owner_mask: u32,
        group_mask: u32,
    ) -> ObjectPart {
        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(0x8460_0001);
        root.owner_id = owner;
        root.group_id = group;
        root.base_mask = base;
        root.owner_mask = owner_mask;
        root.group_mask = group_mask;
        root
    }

    /// The target `with_target` (frame.rs 40173–40175) builds, over
    /// `with_target_attachment` (40199): the four scalars of one part and of its
    /// own root, the masks derived from it, and neither the attachment nor the
    /// deleted flag either gate can reach from a packet.
    fn script_target(root: &ObjectPart) -> ActionTarget {
        let masks = LinksetPermissions::from_parts(root, &[]);
        ActionTarget {
            root: TargetPart::from(root),
            part: TargetPart::from(root),
            masks,
            attachment: false,
            deleted: false,
        }
    }

    /// [`script_target`] with the worn flag set, the one field
    /// `Scene::with_target_attachment` (frame.rs 40199) fills from
    /// `StoredScene::is_attachment` and `Scene::with_target` (40173) leaves false.
    fn script_worn_target(root: &ObjectPart) -> ActionTarget {
        let masks = LinksetPermissions::from_parts(root, &[]);
        ActionTarget {
            root: TargetPart::from(root),
            part: TargetPart::from(root),
            masks,
            attachment: true,
            deleted: false,
        }
    }

    /// [`script_actor`] with the region's permissions mode and the value a bypass
    /// answers set. Those are the two fields the script gates read ahead of every
    /// mask, and the region fills them from `StaffPermissions`
    /// (`ferroan-region/src/main.rs` 489–493).
    fn in_mode<'a>(
        actor: &ActionPermissions<'a>,
        mode: PermissionMode,
        bypass_value: bool,
    ) -> ActionPermissions<'a> {
        ActionPermissions {
            agent: actor.agent,
            is_god: actor.is_god,
            mode,
            membership: actor.membership,
            part_membership: actor.part_membership,
            presence: actor.presence,
            administrator: actor.administrator,
            bypass_value,
            script_editors_admins_only: actor.script_editors_admins_only,
            service_group_powers: actor.service_group_powers,
            friend_grant: actor.friend_grant,
        }
    }

    /// One task-inventory row, the shape `GetObjectItemPermissions`
    /// (PermissionsModule.cs 1042–1068) reads: its owner, its group and the two
    /// permission words. `ScriptRunning` and the grant pair are Q509a's and Q809's
    /// and play no part here.
    fn script_item(
        owner: Uuid,
        group: Uuid,
        current: u32,
        group_permissions: u32,
    ) -> InventoryItem {
        InventoryItem {
            item_id: Uuid::from_u128(0x8460_0011),
            parent_part_id: Uuid::nil(),
            asset_id: Uuid::from_u128(0x8460_0021),
            parent_id: Uuid::nil(),
            inv_type: crate::INV_TYPE_LSL,
            asset_type: crate::stored_scene::ASSET_TYPE_LSL_TEXT,
            name: "counter".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: String::new(),
            xml_creator_data: None,
            owner_id: owner,
            last_owner_id: Uuid::nil(),
            group_id: group,
            next_permissions: current,
            current_permissions: current,
            base_permissions: current,
            everyone_permissions: 0,
            group_permissions,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
            owner_changed: false,
        }
    }

    /// `CanResetScript` (PermissionsModule.cs 2540–2553) reads the object mask
    /// and nothing else, and it reads it without the lock: the pin's third
    /// argument is `denyOnLocked` and it is false here (2549), so a locked root
    /// strips nothing (940–941) and the gate answers on the group slot alone.
    ///
    /// Four things would pass a gate that read the item, honoured the lock, or
    /// asked the presence's membership cache instead of the group service, and
    /// each is red on one arm below: a stranger with no membership, a member
    /// whose powers the service holds and the cache does not, the same member on
    /// a locked root, and an administrator on an object whose masks give nothing
    /// at all.
    #[test]
    fn the_reset_gate_reads_the_object_mask_alone() {
        let group = Uuid::from_u128(SCRIPT_GROUP);
        let agent = Uuid::from_u128(SCRIPT_AGENT);
        let other = Uuid::from_u128(SCRIPT_OTHER);
        // Moddable and copyable to the group, and not to the public: the
        // everyone slot carries no Modify whatever (client_flags.rs 140).
        let open = script_root(
            other,
            group,
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_MOVE,
            PERM_MODIFY | PERM_COPY,
        );
        let target = script_target(&open);

        // A stranger with no membership in the group.
        let stranger = script_actor(&no_service_powers, agent, false);
        assert!(
            !stranger.can_reset_script(&target),
            "1039's everyone slot carries no Modify"
        );

        // A member whose powers the group service holds. The wired `membership`
        // is `None`, so an arm that read the cache would refuse this too.
        let member = |asked: Uuid| (asked == group).then_some(0);
        let member = script_actor(&member, agent, false);
        assert!(
            member.can_reset_script(&target),
            "977 reads the group slot for a member of the object's group"
        );

        // The same member on a locked root: Move off, so `unlocked` is false and
        // `honor_lock` would strip Modify. `CanResetScript` passes false, so it
        // does not — and this is the one arm the edit gate answers differently.
        let locked = script_root(
            other,
            group,
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY,
            PERM_MODIFY | PERM_COPY,
        );
        let locked_target = script_target(&locked);
        assert!(
            member.can_reset_script(&locked_target),
            "2549 passes denyOnLocked false, so the lock strips nothing"
        );
        let full = script_item(other, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);
        assert!(
            !member.can_edit_script(&locked_target, Some(&full)),
            "2137 passes denyOnLocked true, so the same locked root strips Modify \
             from the edit gate and not from the reset gate"
        );

        // An administrator, on an object whose masks give nothing to anyone.
        // There is no administrator arm ahead of `CanResetScript` (2540–2553):
        // the admin answers through `GetObjectPermissions`'s own arm (944–950),
        // which returns `AllEffective` because `locked` is false on that call.
        let bare = script_root(other, Uuid::nil(), 0, 0, 0);
        let bare_target = script_target(&bare);
        let admin = script_actor(&no_service_powers, agent, true);
        assert!(
            admin.can_reset_script(&bare_target),
            "944–950 answers AllEffective for an administrator"
        );
        assert!(
            admin.can_edit_script(&bare_target, None),
            "CanViewScript 2089–2090 answers true for an administrator ahead of every mask"
        );
    }

    /// `CanEditScript` (PermissionsModule.cs 1421–1433) over `CanViewScript`'s
    /// prim-inventory branch (2083–2164): the object's Modify mask with the lock
    /// honoured (2137), then the item's own Modify and Copy bits (2149–2160),
    /// and a null item refuses (2141–2143).
    ///
    /// The item half is `GetObjectItemPermissions` (1042–1068), so the item arms
    /// below are its answers: the item's own word for its owner, the group's
    /// word for a member of the group the item belongs to, the owner's word for
    /// a member with ObjectManipulate when the group owns the item itself, and
    /// nothing for anyone else. A gate that asked only the object's mask would
    /// pass the owner's item and be red on the last two, and one that asked only
    /// the item would pass all of them and be red on the two object arms. The
    /// administrator answer is the last pair of
    /// `the_reset_gate_reads_the_object_mask_alone` above, because 1426's rule
    /// sends it away before either mask.
    ///
    /// The lock is the third difference from `can_reset_script`: the pin passes
    /// `denyOnLocked` false at 2549 and true at 2137.
    #[test]
    fn the_edit_gate_needs_the_object_modify_and_the_items_full_perms() {
        let group = Uuid::from_u128(SCRIPT_GROUP);
        let agent = Uuid::from_u128(SCRIPT_AGENT);
        let other = Uuid::from_u128(SCRIPT_OTHER);
        let member = |asked: Uuid| (asked == group).then_some(0);
        let manipulator = |asked: Uuid| (asked == group).then_some(OBJECT_MANIPULATE);
        let actor = script_actor(&member, agent, false);

        // The item the packet names is the one read: `Scene.SetScriptRunning`
        // (3561–3574) passes the packet's item id straight to `CanEditScript`,
        // and `CanViewScript` takes it off the part's inventory at 2141. The
        // object is the agent's own, so the object gate answers at 963 and only
        // the item can refuse below.
        let mine = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_MOVE,
            0,
        );
        let mine_target = script_target(&mine);
        let full = script_item(agent, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);
        assert!(
            actor.can_edit_script(&mine_target, Some(&full)),
            "1046 answers the item's own word for its owner, and it carries Modify and Copy"
        );

        // Modify without Copy, and Copy without Modify: both refuse, which is
        // the commented-out Transfer term at 2149–2158 leaving the pair alone.
        let mod_only = script_item(agent, Uuid::nil(), PERM_MODIFY, 0);
        let copy_only = script_item(agent, Uuid::nil(), PERM_COPY, 0);
        assert!(
            !actor.can_edit_script(&mine_target, Some(&mod_only)),
            "a no-copy script is not editable"
        );
        assert!(
            !actor.can_edit_script(&mine_target, Some(&copy_only)),
            "a no-mod script is not editable"
        );

        // A part with no such item answers the pin's null (2142–2143) and
        // refuses, however moddable the object is.
        assert!(
            !actor.can_edit_script(&mine_target, None),
            "2141–2143 refuses a missing item"
        );

        // An object whose mask gives the agent no Modify refuses whatever the
        // item says: 2137–2139 runs ahead of the item read. The base mask drops
        // Modify as well, because 133 re-adds it to the owner's word out of
        // `owner_mask` and 137 caps both words at the base.
        let no_modify = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE & !PERM_MODIFY,
            PERM_COPY | PERM_MOVE,
            0,
        );
        let no_modify_target = script_target(&no_modify);
        assert!(
            !actor.can_edit_script(&no_modify_target, Some(&full)),
            "2137 refuses before the item is read"
        );
        // …and the reset gate on the same object reads the same word without the
        // lock, so it refuses too: the two gates differ on the lock and on the
        // item, not on the object's Modify.
        assert!(
            !actor.can_reset_script(&no_modify_target),
            "CanResetScript reads the same object mask (2549)"
        );

        // The lock, on an object the agent owns and an item carrying both bits.
        // Move off makes `unlocked` false (client_flags.rs 150), and 450 then
        // strips Modify for the gate that honours the lock and not for the one
        // that does not.
        let locked = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY,
            0,
        );
        let locked_target = script_target(&locked);
        assert!(
            actor.can_reset_script(&locked_target),
            "2549 passes denyOnLocked false, so the lock strips nothing"
        );
        assert!(
            !actor.can_edit_script(&locked_target, Some(&full)),
            "2137 passes denyOnLocked true, so the same locked root strips Modify \
             from the edit gate and not from the reset gate"
        );

        // The item's group. A member of a group the item belongs to reads the
        // item's group word (1058), and a member with ObjectManipulate on an
        // item the group itself owns reads the owner's word (1053–1057).
        let deeded = script_root(
            group,
            group,
            PERM_ALL_EFFECTIVE,
            PERM_ALL_EFFECTIVE,
            PERM_ALL_EFFECTIVE,
        );
        let deeded_target = script_target(&deeded);
        let group_word = script_item(other, group, PERM_MODIFY, PERM_MODIFY | PERM_COPY);
        let member_of_group = script_actor(&member, agent, false);
        assert!(
            member_of_group.can_edit_script(&deeded_target, Some(&group_word)),
            "1058 answers the item's group word for a member"
        );
        let owner_word = script_item(group, group, PERM_MODIFY | PERM_COPY, 0);
        let manipulator_actor = script_actor(&manipulator, agent, false);
        assert!(
            manipulator_actor.can_edit_script(&deeded_target, Some(&owner_word)),
            "1053–1057 answers the owner's word under ObjectManipulate"
        );
        // …and without that power the same item answers the group word, which
        // here carries no Copy, so it refuses.
        assert!(
            !member_of_group.can_edit_script(&deeded_target, Some(&owner_word)),
            "without ObjectManipulate the group word answers and it carries no Copy"
        );

        // Nobody else gets nothing (1067). The object is the agent's own, so the
        // object gate answers, and the item belongs to a group the agent is not a
        // member of: the powers lookup answers nothing and the item's two words
        // are never read, however full they are. A gate that read the group slot
        // out of the wired membership cache instead of the group service would
        // answer nothing here too — which is why the member arms above are the
        // ones that pin the slot down.
        let deeded_item = script_item(
            other,
            group,
            PERM_MODIFY | PERM_COPY,
            PERM_MODIFY | PERM_COPY,
        );
        let outsider = script_actor(&no_service_powers, agent, false);
        assert!(
            !outsider.can_edit_script(&mine_target, Some(&deeded_item)),
            "1067 answers 0 for a non-member"
        );
    }

    /// `CanEditScript`'s `allowed_script_editors` rule
    /// (`PermissionsModule.cs` 1426–1427), which an ordinary owner of a
    /// modifiable object holding a copyable, modifiable script passes under
    /// `UserSet.All` (102) and fails under `Administrators` (Q846's review
    /// FIX). One actor and one object throughout, so every assertion below is
    /// decided by the setting and not by a mask: the object is the actor's own,
    /// moddable and copyable to them, and the script's two words carry Modify
    /// and Copy (2149–2160), which is exactly the case the review names.
    ///
    /// Five things would pass a gate that read the setting in the wrong place,
    /// read it on the reset gate too, or dropped it: the same actor under `All`,
    /// an administrator under it (1426–1427 falls through to `CanViewScript`'s
    /// administrator arm, 944–950), the two mode arms ahead of it (1424 and the
    /// handler-less scene, `Scene.Permissions.cs` 675–687), and the reset, whose
    /// method (2540–2553) reads no such field.
    #[test]
    fn the_script_editors_setting_refuses_an_ordinary_owner_alone() {
        let agent = Uuid::from_u128(SCRIPT_AGENT);
        let root = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_MOVE,
            0,
        );
        let target = script_target(&root);
        let item = script_item(agent, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);

        // The pin's default admits the owner, so the rule below is the only
        // difference between this actor and the one next to it.
        let all = script_actor(&no_service_powers, agent, false);
        assert!(
            all.can_edit_script(&target, Some(&item)),
            "102's UserSet.All leaves the owner's own masks to decide"
        );
        assert!(
            all.can_reset_script(&target),
            "the same owner resets, which 2540–2553 decides on the object alone"
        );

        let mut restricted = script_actor(&no_service_powers, agent, false);
        restricted.script_editors_admins_only = true;
        assert!(
            !restricted.can_edit_script(&target, Some(&item)),
            "1426–1427 refuses an owner the module does not regard as an \
             administrator, ahead of the masks 1432 reaches"
        );
        assert!(
            restricted.can_reset_script(&target),
            "CanResetScript (2540–2553) reads no allowed-script-editors field, \
             so the setting must not reach it"
        );

        let mut admin = script_actor(&no_service_powers, agent, true);
        admin.script_editors_admins_only = true;
        assert!(
            admin.can_edit_script(&target, Some(&item)),
            "1426–1427 passes an administrator through to CanViewScript"
        );

        // The two arms ahead of the rule: `m_bypassPermissions` returns its
        // value at 1424, and a region with no module answers true.
        for mode in [PermissionMode::Bypass, PermissionMode::NoModule] {
            let actor = in_mode(&restricted, mode, true);
            assert!(
                actor.can_edit_script(&target, Some(&item)),
                "{mode:?} answers before 1426–1427 is reached"
            );
        }
    }

    /// The Q897 recording read back through this gate: every row of
    /// `fixtures/permissions/script-creators.json`, which asks the pin's own
    /// `CanCreateObjectInventory` (`PermissionsModule.cs` 2445–2470 at Pin10) four
    /// questions over one scene and one text of `[Permissions]
    /// allowed_script_creators`. `tools/permissions-oracle` compiles the pinned
    /// module in, runs `Initialise` and `AddRegion` over a real `IniConfigSource`,
    /// and reaches both doors through the facade at `Scene.Permissions.cs`
    /// 1086–1098, so the answers are the pin's and not a restatement of them.
    ///
    /// The boolean the gate is driven with is the recording's own answer for the
    /// object's owner, inverted. That prim is its owner's, unlocked and carrying
    /// Modify, so 2459–2461 admits on every row — through the owner's word for an
    /// ordinary owner and through the administrator arm at 943–950 for the four
    /// estate rows — and 2463–2467 is the only arm left that can refuse.
    /// `the_script_creators_key_matches_the_recorded_module`, in
    /// `ferroan-region`'s `config.rs`, is what puts every recorded text through
    /// the region's conversion and proves the inversion; what this test compares
    /// is the pin's answer against the gate's on all four questions.
    ///
    /// Four of the recording's six fields are replayed. `lsl_unknown_object` is
    /// not: 2455–2457 asks the pin for `GetGroupByPrim(objectID)` over an id the
    /// graph holds nothing under, and Ferroan resolves the addressed part before
    /// it reaches this gate — `Scene::apply_rez_new_script`
    /// (`frame/scene_rez_new_script.rs` 309–312) answers `stopped()` on the null
    /// from `local_of_uuid`, which is the pin's own null at 2677 — so no packet
    /// can put a request here that 2455 would refuse. `user_inventory_owner` is
    /// the sibling door at 2478–2488, which this row does not port; the region
    /// test reads it as the measurement of 2465's missing `!IsAdministrator`.
    ///
    /// Five things would let this pass on a gate that was not the pin's, and each
    /// has a row reddening it. A gate that dropped 2463's type test is red on
    /// `notecard_owner`, which the recording answers true on every enforcing row;
    /// one that dropped the presence arm at 2450–2453 is red on `lsl_stranger`,
    /// false under `Enforce` and true on the bypass row; one that dropped the mask
    /// arm at 2459–2461 is red on `lsl_no_modify_owner`; one that carried the
    /// sibling's `!IsAdministrator` from 2484 into 2465 is red on the three
    /// admins-only estate rows, which record a refusal beside an admission; and
    /// one that answered the clause instead of falling through to 2470's true is
    /// red on every admitted row.
    ///
    /// The order of the two arms ahead of the clause is **not** observable here and
    /// this test does not claim it: both refuse, so a gate that read the setting
    /// before the mask gives the same six answers. What the recording does fix is
    /// the bypass, whose arm at 2448 answers before 2450 and before 2463 alike, and
    /// that is the order the review's FIX names.
    #[test]
    fn the_new_script_gate_answers_the_recorded_module_case_by_case() {
        #[derive(serde::Deserialize)]
        struct Recording {
            revision: String,
            cases: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        struct Case {
            input: Input,
            settings: Settings,
            expected: Expected,
        }
        #[derive(serde::Deserialize)]
        struct Input {
            name: String,
        }
        #[derive(serde::Deserialize)]
        struct Settings {
            /// `serverside_object_permissions` (158): false is the bypass arm at
            /// 2448, which answers before every arm below it.
            serverside_object_permissions: bool,
            /// `region_owner_is_god` (164), which with the estate owner set to the
            /// asker makes `IsAdministrator` (622–623) true for them.
            region_owner_is_god: bool,
        }
        #[derive(serde::Deserialize)]
        struct Expected {
            /// 2680's question: an LSL item into the owned prim's inventory.
            lsl_owner: bool,
            /// 2450–2453: an asker the scene holds no presence for.
            lsl_stranger: bool,
            /// 2459–2461: a locked prim whose owner word carries no Modify.
            lsl_no_modify_owner: bool,
            /// 2463's type test: an item that is not LSL.
            notecard_owner: bool,
        }

        let recording: Recording = serde_json::from_str(include_str!(
            "../../../fixtures/permissions/script-creators.json"
        ))
        .expect("the permissions recording is committed");
        assert_eq!(
            recording.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording stands at the pin REFERENCES.md names, so the answers \
             below are the pin's and not another revision's"
        );
        assert!(
            recording.cases.len() >= 2,
            "a table of one case witnesses nothing"
        );

        /// `InventoryType.Notecard`, the word the oracle put in the fifth
        /// question. Ferroan carries no constant for it and needs none: 2463
        /// compares the packet's own word against `InventoryType.LSL` and against
        /// nothing else, so [`crate::INV_TYPE_LSL`] is the only value the port
        /// reads. The literal stands for the recording's, which is the comparison.
        const NOTECARD: i32 = 7;

        let agent = Uuid::from_u128(SCRIPT_AGENT);
        let stranger = Uuid::from_u128(SCRIPT_OTHER);
        // The oracle's first prim: the agent's own, in no group, modifiable and
        // unlocked, so the owner's word and the administrator's both carry Modify.
        let mine = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_TRANSFER | PERM_MOVE,
            0,
        );
        let mine_target = script_target(&mine);
        // The oracle's second prim: the same owner and Move off, so the prim is
        // locked and 952–957 strips Modify from the owner's word. It carries no
        // Modify of its own either, so the row refuses for an administrator too
        // — 945–946's locked-administrator arm strips the bit as well — and the
        // arm ahead of the clause is witnessed on every row.
        let locked = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE,
            PERM_COPY | PERM_TRANSFER,
            0,
        );
        let locked_target = script_target(&locked);

        let mut refused = Vec::new();
        let mut admitted = Vec::new();
        for case in &recording.cases {
            let name = case.input.name.as_str();
            let enforcing = case.settings.serverside_object_permissions;
            // The estate-owner rows make the asker an administrator at
            // 622–623; the stranger is the estate owner on no row, because
            // `region_owner_is_god` sets the estate owner to `Agent` and not to
            // anybody the scene holds a presence for besides.
            let mode = if enforcing {
                PermissionMode::Enforce
            } else {
                PermissionMode::Bypass
            };
            let owner_actor = in_mode(
                &script_actor(&no_service_powers, agent, case.settings.region_owner_is_god),
                mode,
                true,
            );
            let stranger_actor = ActionPermissions {
                agent: stranger,
                presence: PresenceState::Missing,
                ..in_mode(
                    &script_actor(&no_service_powers, stranger, false),
                    mode,
                    true,
                )
            };
            // Under `Enforce` the recorded owner answer is the key's reading
            // inverted. Under bypass 2448 answers before 2463, so the recording
            // says nothing about which reading the region holds and the gate has
            // to give the same answer under both.
            let readings = if enforcing {
                vec![!case.expected.lsl_owner]
            } else {
                vec![false, true]
            };
            for &admins_only in &readings {
                assert_eq!(
                    owner_actor.can_create_object_inventory(
                        &mine_target,
                        crate::INV_TYPE_LSL,
                        admins_only
                    ),
                    case.expected.lsl_owner,
                    "{name}: 2680's question, the arm the clause decides"
                );
                assert_eq!(
                    stranger_actor.can_create_object_inventory(
                        &mine_target,
                        crate::INV_TYPE_LSL,
                        admins_only
                    ),
                    case.expected.lsl_stranger,
                    "{name}: 2450–2453 refuses an asker with no presence, ahead of \
                     the object and ahead of the key"
                );
                assert_eq!(
                    owner_actor.can_create_object_inventory(
                        &locked_target,
                        crate::INV_TYPE_LSL,
                        admins_only
                    ),
                    case.expected.lsl_no_modify_owner,
                    "{name}: 2459–2461 runs ahead of the clause, so a locked prim \
                     refuses whoever asks"
                );
                assert_eq!(
                    owner_actor.can_create_object_inventory(&mine_target, NOTECARD, admins_only),
                    case.expected.notecard_owner,
                    "{name}: 2463 opens on LSL and on nothing else"
                );
            }
            if enforcing {
                if case.expected.lsl_owner {
                    admitted.push(name);
                } else {
                    refused.push(name);
                }
            }
        }
        // The table is not one-sided: the key refuses some texts and admits
        // others, and a gate that answered the same twice would pass every row.
        assert!(
            !refused.is_empty() && !admitted.is_empty(),
            "the recording has to carry both a refused and an admitted text under \
             `Enforce`, and it carries {:?} and {:?}",
            refused,
            admitted
        );
    }

    /// The region's own permissions mode, ahead of every mask on both gates
    /// (Q846's review FIX 3).
    ///
    /// `CanResetScript`'s first statement is `if (m_bypassPermissions) return
    /// m_bypassPermissionsValue;` (`PermissionsModule.cs` 2543), ahead of
    /// `GetGroupByPrim` (2545) and of `GetObjectPermissions` (2549), and
    /// `CanEditScript`'s is the same line at 1424, ahead of the
    /// `allowed_script_editors` rule (1426) and of `CanViewScript` (1432). A
    /// region with no `DefaultPermissionsModule` installed has no handler for the
    /// scene to consult, so the handler-less `Scene.CanResetScript`
    /// (`Scene.Permissions.cs` 814–826) and `Scene.CanEditScript` (675–687) both
    /// reach their last line and answer true. Ferroan's two other modes are those
    /// two arms and `PermissionMode::Enforce` is the mask below (`client_flags.rs`
    /// 78–83); the region fills all three from `StaffPermissions`
    /// (`ferroan-region/src/main.rs` 489–493).
    ///
    /// One actor and two objects, so that no assertion below is decided by a mask
    /// that would answer the same twice: the object belongs to somebody else and
    /// its three masks are zero, so `Enforce` refuses this actor on it, and the
    /// second is the actor's own and moddable to them, so `Enforce` admits them.
    /// A gate that read the mode after the mask, or read it on one gate and not
    /// the other, is red on at least one of the eight.
    #[test]
    fn both_script_gates_read_the_regions_mode_before_the_mask() {
        let agent = Uuid::from_u128(SCRIPT_AGENT);
        let other = Uuid::from_u128(SCRIPT_OTHER);
        let bare = script_root(other, Uuid::nil(), 0, 0, 0);
        let bare_target = script_target(&bare);
        let theirs = script_item(other, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);
        let mine = script_root(
            agent,
            Uuid::nil(),
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_MOVE,
            0,
        );
        let mine_target = script_target(&mine);
        let own = script_item(agent, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);
        let actor = script_actor(&no_service_powers, agent, false);

        // `Enforce`: the masks decide, and on the two objects they decide
        // differently for the same actor.
        assert!(
            !actor.can_reset_script(&bare_target),
            "1039's everyone slot carries no Modify"
        );
        assert!(
            !actor.can_edit_script(&bare_target, Some(&theirs)),
            "the same, and the item belongs to somebody else too"
        );
        assert!(
            actor.can_reset_script(&mine_target),
            "963 gives the owner Modify"
        );
        assert!(
            actor.can_edit_script(&mine_target, Some(&own)),
            "1046 answers the item's own word for its owner"
        );

        // No module: the handler-less scene answers true on both objects and
        // whatever the bypass value says, because there is no handler to consult
        // and the value is a field of the module that is not there.
        let none = in_mode(&actor, PermissionMode::NoModule, false);
        assert!(
            none.can_reset_script(&bare_target),
            "814–826 reaches its last line with no handler installed"
        );
        assert!(
            none.can_edit_script(&bare_target, Some(&theirs)),
            "675–687 does the same for the edit gate"
        );

        // Bypass answers the configured value and nothing else: a value of true
        // carries this actor through an object that refuses them, and a value of
        // false refuses them on an object whose mask admits. Both are red on a
        // gate that weighed the mask first.
        let granting = in_mode(&actor, PermissionMode::Bypass, true);
        assert!(
            granting.can_reset_script(&bare_target),
            "2543 returns m_bypassPermissionsValue, not the mask"
        );
        assert!(
            granting.can_edit_script(&bare_target, Some(&theirs)),
            "1424 does the same ahead of CanViewScript"
        );
        let refusing = in_mode(&actor, PermissionMode::Bypass, false);
        assert!(
            !refusing.can_reset_script(&mine_target),
            "a bypass configured to refuse refuses the owner too"
        );
        assert!(
            !refusing.can_edit_script(&mine_target, Some(&own)),
            "and the edit gate answers the value on its own"
        );
    }

    /// The worn flag, on the object arm both gates share (Q846's review FIX 4).
    ///
    /// `GetObjectPermissions`'s arms run administrator (944–950), owner
    /// (958–959), **worn** (`if (group.IsAttachment) return 0`, 961–962), then
    /// the friend grant (969–970) and the group and everyone slots. Ferroan's
    /// `object_mask` (451–487) runs the same four in the same order and its worn
    /// arm answers zero, so the rule did not change and what changed is the flag
    /// it reads: both gates built their target through `Scene::with_target`,
    /// whose `attachment: false` is the derez path's on purpose (`frame.rs`
    /// 40173–40175), and a viewer standing inside the object it is asking about
    /// was weighed as if the object were on the ground.
    ///
    /// The actor is a member of the object's group with no powers, so the group
    /// slot answers `Modify` and the unworn object is writable by them; the worn
    /// one is not, whatever the slot says. Each actor acts on an item of their
    /// own, so 1046 answers each word and the object's mask is the only arm that
    /// can refuse either. A second actor owns the object, because 958–959 runs
    /// ahead of 961–962 and the worn flag must not reach the owner arm: a gate
    /// that read `with_target`'s false is red on the two member assertions, and
    /// one that read the flag where the owner arm belongs is red on the last pair.
    #[test]
    fn both_script_gates_refuse_a_worn_object_though_the_group_slot_admits() {
        let group = Uuid::from_u128(SCRIPT_GROUP);
        let owner = Uuid::from_u128(SCRIPT_OTHER);
        let member = Uuid::from_u128(SCRIPT_AGENT);
        // Moddable to the group and to nobody else: the object is not deeded, so
        // the everyone slot carries no Modify whatever and the group slot is what
        // a member reads.
        let root = script_root(
            owner,
            group,
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_MOVE,
            PERM_MODIFY | PERM_COPY,
        );
        let unworn = script_target(&root);
        let worn = script_worn_target(&root);
        // One item per actor, each its own, so 1046 answers each word and the
        // object's mask is the only arm that can refuse either.
        let item = script_item(member, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);
        let owned_item = script_item(owner, Uuid::nil(), PERM_MODIFY | PERM_COPY, 0);
        let powers = |asked: Uuid| (asked == group).then_some(0);
        let member_actor = script_actor(&powers, member, false);
        let owner_actor = script_actor(&no_service_powers, owner, false);

        assert!(
            member_actor.can_reset_script(&unworn),
            "977 reads the group slot for a member of the object's group"
        );
        assert!(
            member_actor.can_edit_script(&unworn, Some(&item)),
            "the same object and the same member, on the edit gate"
        );
        assert!(
            !member_actor.can_reset_script(&worn),
            "961–962 answers 0 for a worn group, ahead of the group slot"
        );
        assert!(
            !member_actor.can_edit_script(&worn, Some(&item)),
            "and the edit gate reads the same object mask at 2137"
        );

        // The owner, on the worn object: 958–959 returns before 961–962.
        assert!(
            owner_actor.can_reset_script(&worn),
            "958–959 runs ahead of the worn arm"
        );
        assert!(
            owner_actor.can_edit_script(&worn, Some(&owned_item)),
            "and so does the edit gate"
        );
    }

    /// `CanEditNotecard`'s prim-inventory walk is inline and not
    /// `GetObjectItemPermissions`, and the two part company twice.
    ///
    /// The pin's branch (`PermissionsModule.cs` 1491–1510) sends a row whose
    /// `OwnerID` is not the caller's into the group walk and refuses it there
    /// when `GroupID.IsZero()`. `GetObjectItemPermissions` (1042–1068) has no
    /// such arm: it answers `AllEffective` for an administrator whatever the
    /// row's owner and group are, so a gate that read [`Self::item_mask`] would
    /// admit an administrator the pin refuses. The second difference runs the
    /// other way and needs a caller who is *not* an administrator: where the
    /// group owns the row and carries `ObjectManipulate` but the row's own bits
    /// are short of Modify-and-Copy, 1502–1507 does not return — it falls
    /// through to the `GroupPermissions` test at 1508 and admits on those —
    /// while `item_mask` answers `CurrentPermissions` at 1060 and the caller's
    /// Modify-and-Copy test refuses.
    ///
    /// Every actor below passes the object mask at 1483 first, so the row is the
    /// only thing left that can decide: the object is moddable to its owner and
    /// to the group that owns it, and an administrator is `AllEffective` to
    /// everything.
    #[test]
    fn the_notecard_gate_takes_no_administrator_shortcut() {
        let agent = Uuid::from_u128(SCRIPT_AGENT);
        let owner = Uuid::from_u128(SCRIPT_OTHER);
        let group = Uuid::from_u128(SCRIPT_GROUP);
        let both = PERM_MODIFY | PERM_COPY;
        // Moddable to its owner and to the group that owns it, so 1483 admits
        // every actor here and the row decides.
        let root = script_root(
            owner,
            group,
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_COPY | PERM_MOVE,
            both,
        );
        let target = script_target(&root);
        let admin = script_actor(&no_service_powers, agent, true);

        // 1491–1494: somebody else's row, and no group on it.
        let theirs = script_item(owner, Uuid::nil(), both, both);
        assert!(
            admin.item_mask(&ItemPerms::from(&theirs)) & both == both,
            "the case has to be one `item_mask` would admit, or it witnesses nothing"
        );
        assert!(
            !admin.can_edit_notecard(&target, Some(&ItemPerms::from(&theirs))),
            "1491–1494 refuses an administrator who does not own the row and \
             whose row carries no group, ahead of either permission word"
        );
        assert!(
            !admin.can_edit_notecard(&target, None),
            "1487–1489 refuses where the prim holds no such row at all"
        );

        // 1502–1510, read by a caller who is not an administrator so that
        // `item_mask` falls to its own group arm and not to 1050. The object is
        // deeded to the same id the row's group carries, which is what makes
        // `ti.GroupID.Equals(ti.OwnerID)` true at 1502.
        let deeded_root = script_root(
            owner,
            owner,
            PERM_ALL_EFFECTIVE,
            PERM_MODIFY | PERM_MOVE,
            both,
        );
        let deeded = script_target(&deeded_root);
        let manipulate = |asked: Uuid| (asked == owner).then_some(OBJECT_MANIPULATE);
        let member = script_actor(&manipulate, agent, false);
        // The row's own bits are short and its group word is full.
        let short = script_item(owner, owner, PERM_MODIFY, both);
        assert_eq!(
            member.object_mask(&deeded, true, false, true) & PERM_MODIFY,
            PERM_MODIFY,
            "the case has to pass 1483 on the object's mask alone"
        );
        assert!(
            member.can_edit_notecard(&deeded, Some(&ItemPerms::from(&short))),
            "1502–1507 falls through when the row's own bits are short, and \
             1508–1510 admits on the group word"
        );
        // The same row with a group word that is short too: nothing admits it.
        let short_word = script_item(owner, owner, PERM_MODIFY, PERM_MODIFY);
        assert!(
            !member.can_edit_notecard(&deeded, Some(&ItemPerms::from(&short_word))),
            "1511 refuses where neither word carries Modify and Copy"
        );
    }
}
