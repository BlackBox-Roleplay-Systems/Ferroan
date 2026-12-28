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
// Ported from PermissionsModule.cs, Scene.Permissions.cs, SceneObjectGroup.Inventory.cs,
// SceneObjectPart.cs, SceneObjectPartInventory.cs and GodController.cs at Tranquillity
// c401bceecd1684832ae8ba86a31b5ee01a4ded7b. ObjectManipulate follows GroupManager.cs
// at libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b.

//! Per-recipient permission bits for a prim update.

use ferroan_types::{PERM_ALL_EFFECTIVE, PERM_COPY, PERM_MODIFY, PERM_MOVE, PERM_TRANSFER};
use uuid::Uuid;

use crate::ObjectPart;

const MODIFY: u32 = 0x4;
const COPY: u32 = 0x8;
const ANY_OWNER: u32 = 0x10;
const YOU_OWNER: u32 = 0x20;
const MOVE: u32 = 0x100;
const TRANSFER: u32 = 0x2_0000;
const GROUP_OWNED: u32 = 0x4_0000;
const OWNER_MODIFY: u32 = 0x1000_0000;
const DEFAULT_FLAGS: u32 = MODIFY | COPY | MOVE | TRANSFER | YOU_OWNER | ANY_OWNER | OWNER_MODIFY;
pub(crate) const OBJECT_MANIPULATE: u64 = 1 << 38;
/// `GroupPowers.ObjectSetForSale` (GroupManager.cs at libopenmetaverse
/// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b). `CanSellObject` asks for this
/// bit when a deeded group's member sells its object.
pub(crate) const OBJECT_SET_FOR_SALE: u64 = 1 << 39;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PermissionMode {
    #[default]
    Enforce,
    Bypass,
    NoModule,
}

/// Resolved presence and service data for the recipient of this part. A membership
/// with zero powers still grants the group's shared permissions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewerPermissions {
    pub agent: Uuid,
    pub is_god: bool,
    pub mode: PermissionMode,
    pub friend_grant_from: Option<Uuid>,
    /// The part's group and the recipient's powers in it.
    pub membership: Option<(Uuid, u64)>,
}

impl From<Uuid> for ViewerPermissions {
    fn from(agent: Uuid) -> Self {
        Self {
            agent,
            ..Self::default()
        }
    }
}

/// Effective linkset permissions. Inventory in any linked part can narrow the masks.
#[derive(Clone, Copy, Debug)]
pub struct LinksetPermissions {
    pub(crate) root: Uuid,
    pub(crate) unlocked: bool,
    pub(crate) effective_owner: u32,
    pub(crate) group: u32,
    pub(crate) group_or_everyone: u32,
    pub(crate) everyone: u32,
}

impl LinksetPermissions {
    /// The fold over an owned slice of members, the shape every caller outside
    /// the permission gates passes. [`Self::from_part_refs`] is the same fold
    /// over members held by reference.
    pub fn from_parts(root: &ObjectPart, children: &[ObjectPart]) -> Self {
        Self::fold(root, children.iter())
    }

    /// [`Self::from_parts`] over members the caller already holds behind a
    /// reference — a store's own entries, or runtime parts under the store's
    /// lock.
    ///
    /// The fold reads three permission columns off every inventory item of
    /// every member (`current_permissions`, `group_permissions`,
    /// `everyone_permissions`, behind the item type that says whether they
    /// apply) and six scalars off the root, and no other field of any of them.
    /// A member's name, description, sale fields and inventory text are not
    /// permission fields, so a caller that holds its members by reference has
    /// no reason to deep-copy their inventories — every `String` in every item
    /// of every member — in order to be counted. That copy is what Q856's
    /// review measured on the frame thread: one viewer opening the contents of
    /// a two-part object allocating the whole of its child's inventory to
    /// answer a gate the child never contributes a word to.
    pub fn from_part_refs<'a>(
        root: &'a ObjectPart,
        children: impl IntoIterator<Item = &'a ObjectPart>,
    ) -> Self {
        Self::fold(root, children.into_iter())
    }

    /// The fold both entry points share: the root's own scalars and items, then
    /// every member's items, then the mask rules the pin applies to what they
    /// leave.  The root carries the same `'a` as the members so the two can be
    /// chained: it contributes its own items and no reference out of the fold.
    fn fold<'a>(root: &'a ObjectPart, children: impl Iterator<Item = &'a ObjectPart>) -> Self {
        let mut owner = root.owner_mask;
        let mut group = root.group_mask;
        let mut everyone = root.everyone_mask;
        let modern = root.creation_date == 0 || root.creation_date > 1_493_574_994;
        for item in std::iter::once(root).chain(children).flat_map(|p| &p.items) {
            if item.inv_type != 3 {
                // InventoryType.Landmark
                owner &= item.current_permissions;
                group &= item.group_permissions;
                if modern {
                    everyone &= item.everyone_permissions;
                }
            }
        }
        owner |= root.owner_mask & (PERM_MOVE | PERM_MODIFY);
        if owner & (PERM_COPY | PERM_TRANSFER) == 0 {
            owner |= PERM_TRANSFER;
        }
        owner &= (root.base_mask & PERM_ALL_EFFECTIVE) | PERM_MOVE;
        group |= root.group_mask & (PERM_MOVE | PERM_MODIFY);
        everyone |= root.everyone_mask & PERM_MOVE;
        everyone &= !PERM_MODIFY;
        if root.base_mask & PERM_TRANSFER == 0 {
            group &= !PERM_COPY;
            everyone &= !PERM_COPY;
        } else {
            group |= owner & PERM_TRANSFER;
            everyone |= owner & PERM_TRANSFER;
        }
        Self {
            root: root.uuid,
            unlocked: root.owner_mask & PERM_MOVE != 0,
            effective_owner: owner,
            group: group & owner,
            group_or_everyone: (group | everyone) & owner,
            everyone: everyone & owner,
        }
    }
}

/// The four scalars a permission gate reads off one part.
///
/// [`crate::object_permissions::ActionTarget`] carries this and not an
/// [`ObjectPart`], because the contents door resolves its target **before** the
/// file's byte bound runs: a gate that held the part would copy every inventory
/// name and description in it — up to the 16 MiB that bound allows, and more on
/// the request that reaches it a byte over — on every viewer's open, admitted or
/// refused (Q856).
///
/// What the gates read is the whole of this: [`LinksetPermissions::from_part_refs`]
/// folds three permission columns off the inventory items and nothing else,
/// [`PartPermissions::new`] reads `owner_id`, `group_id` and `owner_mask`,
/// [`crate::object_owner::can_deed_object`] reads `group_id` and `owner_id`, and
/// the frame's own doors read `uuid`, `owner_id` and `group_id`. No gate reads a
/// part's text, its sale fields or its inventory, and that is what lets the
/// target be four scalars rather than a part. A field added here that owns heap
/// would put the copy back, and the const bound under this type fails the build
/// when one is; `the_permission_target_reads_the_four_words_the_gates_read`
/// holds the wiring beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetPart {
    pub uuid: Uuid,
    pub owner_id: Uuid,
    pub group_id: Uuid,
    pub owner_mask: u32,
}

/// The bound the doc above promises, held at compile time so that it is held in
/// every profile and not only where a test runs. Three uuids and a mask are the
/// whole of the four words a gate reads; a `String`, a `Vec`, an `Arc` or a box
/// cannot fit beside them, so this fails the build the moment one is added. The
/// allocation the review measured is not countable from this crate — the workspace
/// forbids unsafe code, so there is no `#[global_allocator]` to count through, and
/// a process-wide counter would race the test bodies `cargo test` runs in parallel
/// — so the shape is witnesses and not one, and a copy of a part answers
/// the same four words at a fresh allocation, which no bound on this type can see.
///
/// Two channels hold that copy, and they meet at different places.
/// `StoredScene::with_linkset_gate_target` hands its body the two parts by
/// reference, so a copy inserted between the walk and the body answers a fresh
/// allocation the body can name, and
/// `the_gate_target_shares_the_snapshot_a_viewer_opened` holds it. A copy taken
/// *inside* the body is past that channel: the body is handed the store's borrows
/// either way, so reading the addresses delivered to it witnesses the hand-off and
/// nothing downstream of it. That is what [`named_part`] and [`named_root`] add —
/// they name the allocation each projection is handed, on the argument to
/// [`TargetPart::from`] itself, so a case can hold the production door's own words
/// against the store's allocation rather than against a callback of its own.
///
/// [`crate::object_permissions::ActionTarget`] naming this type instead of
/// [`ObjectPart`] stays the witness the compiler already holds.
const _: () = assert!(
    std::mem::size_of::<TargetPart>()
        <= 3 * std::mem::size_of::<Uuid>() + std::mem::size_of::<u32>(),
    "TargetPart must stay the four scalars a permission gate reads"
);

impl From<&ObjectPart> for TargetPart {
    fn from(part: &ObjectPart) -> Self {
        Self {
            uuid: part.uuid,
            owner_id: part.owner_id,
            group_id: part.group_id,
            owner_mask: part.owner_mask,
        }
    }
}

/// The borrow the addressed part's four permission words are read off, with the
/// allocation they come from named under `cfg(test)`.
///
/// It answers its argument, and where there are no tests that is all it ever
/// does; the name is what the gate case reads. It rides on the argument to
/// [`TargetPart::from`] and not beside the projection, because beside it a copy
/// taken one expression later would leave the name pointing at the store's part
/// while the words came out of the copy. On the argument the two cannot come
/// apart: bypass this function and the slot stays at zero rather than naming
/// anything, and hand it a copy and the slot names the copy's own allocation,
/// which cannot share one with a part the store still holds.
///
/// `Scene::with_target_attachment` is the only caller, and every gate that
/// resolves its target through the store's borrow reads its words off what this
/// answers. The media write does not: it answers the two owned out of
/// `StoredScene::linkset_target` and projects them itself, which is that write's
/// own reading and not this pair's.
pub(crate) fn named_part(part: &ObjectPart) -> &ObjectPart {
    #[cfg(test)]
    gate_projection::record_part(part);
    part
}

/// The borrow the linkset root's four permission words are read off, with the
/// allocation they come from named under `cfg(test)`, for the reason
/// [`named_part`] gives.
pub(crate) fn named_root(root: &ObjectPart) -> &ObjectPart {
    #[cfg(test)]
    gate_projection::record_root(root);
    root
}

/// The allocation each of the gate's two projections read from, for the case that
/// holds them.
///
/// Test-only. A thread-local because the gate runs on the calling thread and
/// libtest reuses its threads, so `take` clears whatever a previous case on the
/// same thread left behind — the shape `parcels/join.rs`'s `walk_steps` already
/// holds for the same reason: a witness structural in every profile, read instead
/// of a clock (Q867 bars a timing bound) and instead of a counting
/// `#[global_allocator]` (`unsafe_code = "forbid"` refuses the impl).
///
/// The two slots are separate, and a solo prim fills both with one allocation, so
/// a copy of either part reddens the case that reads them. A projection that
/// bypasses `named_part` and `named_root` leaves a slot at zero rather than naming
/// anything; one that hands them a copy records the copy's own address, which
/// cannot share one with a part the store still holds.
#[cfg(test)]
pub(crate) mod gate_projection {
    use std::cell::Cell;

    use crate::ObjectPart;

    thread_local! {
        static PART_SOURCE: Cell<usize> = const { Cell::new(0) };
        static ROOT_SOURCE: Cell<usize> = const { Cell::new(0) };
    }

    /// Records the allocation `part`'s four words were read from.
    pub(super) fn record_part(part: &ObjectPart) {
        PART_SOURCE.with(|slot| slot.set(part as *const ObjectPart as usize));
    }

    /// Records the allocation `root`'s four words were read from.
    pub(super) fn record_root(root: &ObjectPart) {
        ROOT_SOURCE.with(|slot| slot.set(root as *const ObjectPart as usize));
    }

    /// The two allocations the last two projections read from, cleared.
    pub(crate) fn take() -> (usize, usize) {
        (
            PART_SOURCE.with(|slot| slot.replace(0)),
            ROOT_SOURCE.with(|slot| slot.replace(0)),
        )
    }
}

/// Permission inputs retained with the common update block.
#[derive(Clone, Copy, Debug)]
pub struct PartPermissions {
    owner: Uuid,
    group: Uuid,
    owner_mask: u32,
    attachment: bool,
    linkset: LinksetPermissions,
}

impl PartPermissions {
    pub fn new(part: TargetPart, linkset: LinksetPermissions, attachment: bool) -> Self {
        Self {
            owner: part.owner_id,
            group: part.group_id,
            owner_mask: part.owner_mask,
            attachment,
            linkset,
        }
    }

    pub(crate) fn owns(&self, agent: Uuid) -> bool {
        agent == self.owner
    }

    /// Scene.Permissions seeds all default bits and intersects the handler's result
    /// with its input. In particular, a handler alone cannot introduce GroupOwned (TB95).
    pub fn viewer_flags(&self, effective_object_flags: u32, viewer: ViewerPermissions) -> u32 {
        let input = effective_object_flags | DEFAULT_FLAGS;
        if viewer.mode == PermissionMode::NoModule {
            return input;
        }
        input & self.module_flags(input, viewer)
    }

    pub(crate) fn selectable(&self, viewer: ViewerPermissions) -> bool {
        // These three bits are all in the dispatcher's initial DEFAULT_FLAGS.
        self.viewer_flags(0, viewer) & (MOVE | MODIFY | OWNER_MODIFY) != 0
    }

    fn module_flags(&self, input: u32, viewer: ViewerPermissions) -> u32 {
        if input == 0 {
            return 0;
        }
        let flags = input & !DEFAULT_FLAGS;
        let unlocked = self.linkset.unlocked;
        let own = viewer.agent == self.owner;
        if viewer.is_god {
            return flags
                | if own && !unlocked {
                    COPY | TRANSFER | YOU_OWNER | ANY_OWNER
                } else {
                    DEFAULT_FLAGS
                };
        }
        if viewer.mode == PermissionMode::Bypass {
            return flags | owner_flags(self.owner_mask, true);
        }
        let mut owner = self.linkset.effective_owner;
        if own {
            return flags | owner_flags(owner, unlocked);
        }

        let any_owner = if self.owner.is_nil() { 0 } else { ANY_OWNER };
        if !self.attachment {
            if owner & PERM_TRANSFER == 0 {
                owner &= !PERM_COPY;
            }
            let deeded = self.owner == self.group;
            if !deeded && viewer.friend_grant_from == Some(self.owner) {
                return flags | owner_flags(owner, unlocked);
            }
            if let Some((id, powers)) = viewer.membership
                && !self.group.is_nil()
                && self.group == id
            {
                if deeded && powers & OBJECT_MANIPULATE != 0 {
                    return flags | GROUP_OWNED | owner_flags(owner, unlocked);
                }
                let shared = permission_flags(self.linkset.group_or_everyone, unlocked);
                return flags | any_owner | shared | if deeded { GROUP_OWNED } else { 0 };
            }
        }
        flags | any_owner | permission_flags(self.linkset.everyone, unlocked)
    }
}

fn permission_flags(mask: u32, unlocked: bool) -> u32 {
    let mut flags = 0;
    if mask & PERM_COPY != 0 {
        flags |= COPY;
    }
    if mask & PERM_TRANSFER != 0 {
        flags |= TRANSFER;
    }
    if unlocked {
        if mask & PERM_MODIFY != 0 {
            flags |= MODIFY;
        }
        if mask & PERM_MOVE != 0 {
            flags |= MOVE;
        }
    }
    flags
}

fn owner_flags(mask: u32, unlocked: bool) -> u32 {
    let flags = permission_flags(mask, unlocked) | YOU_OWNER | ANY_OWNER;
    if flags & MODIFY != 0 {
        flags | OWNER_MODIFY
    } else {
        flags
    }
}

#[cfg(test)]
mod tests {
    mod actions;

    use super::*;
    use crate::object_permissions::ActionTarget;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        input: Input,
        settings: Settings,
        expected: Expected,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        name: String,
        owns_object: bool,
        deeded: bool,
        member: bool,
        #[serde(default)]
        member_of_other_group: bool,
        powers: u64,
        owner_mask: u32,
        group_mask: u32,
        everyone_mask: u32,
        base_mask: u32,
        flags: u32,
        attachment: bool,
        manager: bool,
        estate_owner: bool,
        user_level: i32,
        inventory_item: Option<Item>,
        friend_can_modify: bool,
        owns_land: bool,
        group_land: bool,
        has_land: bool,
        land_flags: u32,
        #[serde(default)]
        actions: actions::Probe,
        #[serde(default)]
        nil_owner: bool,
        #[serde(default)]
        nil_group: bool,
        creation_date: Option<i32>,
        child: Option<ChildPart>,
        /// The inputs `Scene.Permissions.CanDeedObject` (`Scene.Permissions.cs`
        /// 1017–1033) takes beyond the object and the presence. Absent on every
        /// case that does not ask the gate, which is what `deedCanDeed` being
        /// `null` in `expected` marks.
        deed: Option<actions::DeedProbe>,
    }

    impl Input {
        fn membership_group(&self, object_group: Uuid) -> Uuid {
            if self.member_of_other_group {
                Uuid::from_u128(6)
            } else {
                object_group
            }
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ChildPart {
        owner_mask: u32,
        inventory_item: Option<Item>,
        observe: bool,
    }

    #[derive(Deserialize)]
    struct Item {
        current: u32,
        group: u32,
        everyone: u32,
    }

    #[derive(Deserialize)]
    struct Settings {
        permissionmodules: String,
        serverside_object_permissions: bool,
        allow_grid_gods: bool,
        force_grid_gods_only: bool,
        region_owner_is_god: bool,
        region_manager_is_god: bool,
        automatic_gods: bool,
        implicit_gods: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Expected {
        #[serde(flatten)]
        decisions: actions::Decisions,
        is_god: bool,
        effective_owner_mask: u32,
        effective_everyone_mask: u32,
        effective_group_or_everyone_mask: u32,
        client_flag_input: u32,
        module_client_flags: u32,
        generate_client_flags: u32,
        /// `Scene.Permissions.CanDeedObject`'s own answer, recorded by the
        /// oracle's facade and not restated from the module. `null` where the
        /// case asks no deed question.
        deed_can_deed: Option<bool>,
    }

    // XML2 provides the same part and inventory types used by every region store.
    fn part_with_item() -> ObjectPart {
        crate::from_xml2(concat!(
            "<SceneObjectPart><UUID>aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa1</UUID>",
            "<TaskInventory><TaskInventoryItem><ItemID>bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbb1",
            "</ItemID></TaskInventoryItem></TaskInventory></SceneObjectPart>"
        ))
        .unwrap()
        .parts
        .remove(0)
    }

    #[test]
    fn legacy_linksets_keep_everyone_copy_when_child_inventory_forbids_it() {
        let mut child = part_with_item();
        let mut root = child.clone();
        root.items.clear();
        root.owner_mask = PERM_ALL_EFFECTIVE;
        root.base_mask = PERM_ALL_EFFECTIVE;
        root.everyone_mask = PERM_COPY;
        child.items[0].inv_type = 7;
        child.items[0].current_permissions = PERM_ALL_EFFECTIVE;
        child.items[0].everyone_permissions = 0;
        let children = [child];
        for (date, keep_copy) in [(1_493_574_994, true), (1_493_574_995, false), (0, false)] {
            root.creation_date = date;
            let perms = LinksetPermissions::from_parts(&root, &children);
            assert_eq!(perms.everyone & PERM_COPY != 0, keep_copy);
        }
    }

    #[test]
    fn without_a_module_the_scene_keeps_the_seeded_word() {
        let part = part_with_item();
        let perms = PartPermissions::new(
            (&part).into(),
            LinksetPermissions::from_parts(&part, &[]),
            false,
        );
        let viewer = ViewerPermissions {
            mode: PermissionMode::NoModule,
            ..Default::default()
        };
        assert_eq!(perms.viewer_flags(0x400, viewer), 0x1002_053c);
    }

    /// The four words a gate reads, and the four only.
    ///
    /// [`TargetPart`]'s const bound holds the shape; this holds the wiring. Every
    /// gate answer in this crate and in [`crate::object_permissions`] is computed
    /// from these four, so a conversion that read the wrong field of the part — or
    /// read the root's where the addressed part belongs — moves every answer and is
    /// caught here before any fixture is. The part carries an inventory item, and it
    /// does not reach the target: that is the whole of Q856's remedy, that the copy
    /// the review measured had nothing to copy.
    #[test]
    fn the_permission_target_reads_the_four_words_the_gates_read() {
        let mut part = part_with_item();
        part.owner_id = Uuid::from_u128(7);
        part.group_id = Uuid::from_u128(8);
        part.owner_mask = PERM_ALL_EFFECTIVE;
        let target = TargetPart::from(&part);
        assert_eq!(target.uuid, part.uuid);
        assert_eq!(target.owner_id, part.owner_id);
        assert_eq!(target.group_id, part.group_id);
        assert_eq!(target.owner_mask, part.owner_mask);
        // The four words are read at the time of the call and not held: the part
        // keeps changing under the gate, and the gate answers what it was given.
        part.owner_mask = 0;
        assert_eq!(target.owner_mask, PERM_ALL_EFFECTIVE);
    }

    fn set_inventory(part: &mut ObjectPart, item: Option<&Item>) {
        if let Some(item) = item {
            let entry = &mut part.items[0];
            entry.inv_type = 7; // notecard in the oracle
            entry.current_permissions = item.current;
            entry.group_permissions = item.group;
            entry.everyone_permissions = item.everyone;
        } else {
            part.items.clear();
        }
    }

    fn replay_cases(
        mut check: impl FnMut(&Case, &ActionTarget, ViewerPermissions, bool, &ObjectPart),
    ) {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../fixtures/permissions/objects.json"))
                .unwrap();
        assert_eq!(fixture.cases.len(), 97);
        let template = part_with_item();
        let (agent, owner, group) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        for case in &fixture.cases {
            let Case {
                input,
                settings,
                expected,
            } = case;
            let name = &input.name;
            let mut root = template.clone();
            root.group_id = if input.nil_group { Uuid::nil() } else { group };
            root.owner_id = if input.nil_owner {
                Uuid::nil()
            } else if input.owns_object {
                agent
            } else if input.deeded {
                root.group_id
            } else {
                owner
            };
            root.base_mask = input.base_mask;
            root.owner_mask = input.owner_mask;
            root.group_mask = input.group_mask;
            root.everyone_mask = input.everyone_mask;
            root.creation_date = input.creation_date.unwrap_or_default();
            set_inventory(&mut root, input.inventory_item.as_ref());
            let observe_child = input.child.as_ref().is_some_and(|linked| linked.observe);
            let child = input.child.as_ref().map(|linked| {
                let mut child = template.clone();
                child.uuid = Uuid::from_u128(4);
                child.owner_id = root.owner_id;
                child.group_id = root.group_id;
                child.owner_mask = linked.owner_mask;
                set_inventory(&mut child, linked.inventory_item.as_ref());
                child
            });
            let linkset = LinksetPermissions::from_parts(&root, child.as_slice());
            let part = if observe_child {
                child.as_ref().unwrap()
            } else {
                &root
            };
            // GodController's initial presence state; the module reads IsGod, not viewer UI state.
            let grid_god = (settings.force_grid_gods_only || settings.allow_grid_gods)
                && input.user_level >= 200;
            let estate_god = !settings.force_grid_gods_only
                && ((settings.region_owner_is_god && input.estate_owner)
                    || (settings.region_manager_is_god && (input.manager || input.estate_owner)));
            assert_eq!(settings.permissionmodules, "DefaultPermissionsModule");
            let viewer = ViewerPermissions {
                agent,
                is_god: (grid_god || estate_god)
                    && (settings.automatic_gods || settings.implicit_gods),
                mode: if settings.serverside_object_permissions {
                    PermissionMode::Enforce
                } else {
                    PermissionMode::Bypass
                },
                membership: input
                    .member
                    .then_some((input.membership_group(root.group_id), input.powers)),
                friend_grant_from: input.friend_can_modify.then_some(root.owner_id),
            };
            assert_eq!(viewer.is_god, expected.is_god, "{name}: god state");
            let target = ActionTarget {
                root: TargetPart::from(&root),
                part: part.into(),
                masks: linkset,
                attachment: input.attachment,
                deleted: input.actions.deleted_object,
            };
            check(case, &target, viewer, grid_god || estate_god, part);
        }
    }

    #[test]
    fn every_module_and_viewer_flag_word_matches_pin8() {
        replay_cases(|case, target, viewer, _, part| {
            let input = &case.input;
            let expected = &case.expected;
            let name = &input.name;
            let linkset = target.masks;
            assert_eq!(
                linkset.effective_owner, expected.effective_owner_mask,
                "{name}: owner"
            );
            assert_eq!(
                linkset.everyone, expected.effective_everyone_mask,
                "{name}: everyone"
            );
            assert_eq!(
                linkset.group_or_everyone, expected.effective_group_or_everyone_mask,
                "{name}: group or everyone"
            );
            let perms = PartPermissions::new(part.into(), linkset, input.attachment);
            let effective = input.flags | if part.items.is_empty() { 0x800 } else { 0 };
            let dispatcher_input = effective | DEFAULT_FLAGS;
            assert_eq!(
                dispatcher_input, expected.client_flag_input,
                "{name}: dispatcher input"
            );
            assert_eq!(
                perms.module_flags(dispatcher_input, viewer),
                expected.module_client_flags,
                "{name}: module"
            );
            assert_eq!(
                perms.viewer_flags(effective, viewer),
                expected.generate_client_flags,
                "{name}: viewer"
            );

            // The store restores world objects. Use a linked part so its live Scripted
            // bit survives the load path's separate clearing of that bit on the root.
            // `IsAttachment` goes in as the case carries it: `GetObjectPermissions`
            // returns 0 for a group that is not the viewer's when
            // `group.IsAttachment` (`PermissionsModule.cs` 961 and 1014), so the
            // seven attachment cases below would not reach the recorded word while
            // the builder hardcoded `false` (Q571a).
            let mut child = part.clone();
            child.uuid = Uuid::from_u128(4);
            child.flags = input.flags;
            // The recorded case carries `IsAttachment` alone, and this leg
            // compares only the flag word, which reads `is_some()`. The point
            // and the item id are the part's own state byte and the nil id: the
            // pin's `AttachmentPoint` getter reads `m_rootPart.Shape.State`
            // (`SceneObjectGroup.cs` 448–451), and no recorded case wears a
            // group at a point this fixture names (Q571c).
            let attachment = input.attachment.then(|| crate::prim_update::Attachment {
                point: child.shape.state,
                from_item: Uuid::nil(),
            });
            let update = crate::prim_update::StoredPrimUpdate::from_store(
                &child, &linkset, 2, 1, false, attachment,
            )
            .unwrap();
            assert_eq!(
                update.block_for(viewer).update_flags,
                expected.generate_client_flags,
                "{name}: ObjectUpdate"
            );
        });
    }
}
