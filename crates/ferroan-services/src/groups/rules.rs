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
// Copyright (c) 2026 Ferroan contributors
//
// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/Service/GroupRules.cs
//   Addons/OpenSim.Addons.Groups/Service/GroupsService.cs (OwnerRoleOf, PowersOf)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The `GroupPowers` bit values are OpenMetaverse's, not the pin's source: they
// are read out of the `UtopiaSkye.OpenMetaverse` 1.2.9 assembly that
// Tranquillity ships (REFERENCES.md) — 52 names, `None` at 0 and the 51 powers
// of two whose exponents run 1 through 51, dumped under .NET 10.0.114 (runtime
// 10.0.15) by a scratch probe `docs/found/Q33e.md` records — and the names
// below are the ones the read and write paths name.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `GroupRules`: who a Groups V2 avatar believes, decided from three reads.
//!
//! `GroupRules.cs` 40-176 is the one place every permission the service checks
//! comes from, so this port keeps it one place too. `GroupRules.For` reads the
//! group, its roles and the roles the avatar holds; the read paths of Q33d need
//! three of its answers — whether the group exists, whether the avatar may read
//! the ban list, and the visible-role filter of `_GetGroupRoleMembers` and
//! `GetGroupMembers` — and the write paths of Q33e add the rest the pin's
//! service calls: `ForOther` (71-77), `IsOwner` (84), `CanAssign` (101-108),
//! `CanRemoveFromRole` (115-122), `CanEject` (129-136), `MayChangeGroup`
//! (143-144) and `MayChangeRole` (150-151). Two of the class's members have no
//! caller at the pin — `IsMember` (82) and `RoleExists` (91) — and are not
//! ported; `docs/found/Q33e.md` records both.

use std::sync::Arc;

use uuid::Uuid;

use super::backend::GroupsStoreBackend;
use super::model::{GroupData, RoleData, RoleMembershipData, omv_uuid, parse_u64};
use super::store::StoreError;

/// `GroupRules.AllPowers` (`GroupRules.cs` 42), the viewer's `GP_ALL_POWERS`.
pub const ALL_POWERS: u64 = u64::MAX;

/// OpenMetaverse `GroupPowers.MemberVisible`, bit 47: the role shows in a
/// member list an outsider may read.
pub const MEMBER_VISIBLE: u64 = 1 << 47;

/// OpenMetaverse `GroupPowers.GroupBanAccess`, bit 51: "Manage ban list". The
/// seed's `Bans` role carries exactly this bit, so the replay's
/// `bans holder allowed` step is answered only by a build whose value is the
/// pin's; `docs/found/Q33d.md` measures the `1 << 50` mutation red on it.
pub const GROUP_BAN_ACCESS: u64 = 1 << 51;

// The bits the write paths of Q33e name, read out of the same assembly dump
// the two above came from; `docs/found/Q33e.md` records the run and the enum.
// Each is pinned end to end by a recorded step that turns it on for an actor
// who does not hold every power: the seed's Everyone mask carries
// ChangeOptions, the ejectors' 4 carries Eject, the mentor's 192 carries
// RoleProperties and AssignMemberLimited, and the powers actor's one role —
// its Powers exactly the eight bits below and none other — carries those
// eight, one success per bit. The campaign that measured it mutates each of
// the twelve below and the two above to `1 << 60`, a bit no stored mask, no
// powers set and no actor holds, and reruns the replay: all fourteen go red,
// each on a named step, and `docs/found/Q33e.md` carries the verdicts.

/// OpenMetaverse `GroupPowers.Invite`, bit 1: "Invite new residents".
pub const INVITE: u64 = 1 << 1;
/// OpenMetaverse `GroupPowers.Eject`, bit 2: "Eject residents".
pub const EJECT: u64 = 1 << 2;
/// OpenMetaverse `GroupPowers.ChangeOptions`, bit 3: enrollment and fee. The
/// seed's East `Everyone` role carries exactly this bit.
pub const CHANGE_OPTIONS: u64 = 1 << 3;
/// OpenMetaverse `GroupPowers.CreateRole`, bit 4: "Create new roles".
pub const CREATE_ROLE: u64 = 1 << 4;
/// OpenMetaverse `GroupPowers.DeleteRole`, bit 5: "Delete existing roles".
pub const DELETE_ROLE: u64 = 1 << 5;
/// OpenMetaverse `GroupPowers.RoleProperties`, bit 6: role names, titles and
/// descriptions.
pub const ROLE_PROPERTIES: u64 = 1 << 6;
/// OpenMetaverse `GroupPowers.AssignMemberLimited`, bit 7: assign to a role
/// the assigner holds.
pub const ASSIGN_MEMBER_LIMITED: u64 = 1 << 7;
/// OpenMetaverse `GroupPowers.AssignMember`, bit 8: assign to any role.
pub const ASSIGN_MEMBER: u64 = 1 << 8;
/// OpenMetaverse `GroupPowers.RemoveMember`, bit 9: "Remove Members from
/// Roles".
pub const REMOVE_MEMBER: u64 = 1 << 9;
/// OpenMetaverse `GroupPowers.ChangeActions`, bit 10: a role's abilities.
pub const CHANGE_ACTIONS: u64 = 1 << 10;
/// OpenMetaverse `GroupPowers.ChangeIdentity`, bit 11: charter, insignia,
/// listing, mature and publishing.
pub const CHANGE_IDENTITY: u64 = 1 << 11;
/// OpenMetaverse `GroupPowers.JoinChat`, bit 16: "Join group chat". One of the
/// seven bits `GroupsService.DefaultEveryonePowers` (`GroupsService.cs` 44-51 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) gives every member, and the
/// bit `GroupsMessagingModule.MayChat` (261-265) tests before it lets an agent
/// open or talk in a group chat session. Its value is the pin's own enumeration
/// mirrored in `os-webrtc-janus` as `GroupVoicePolicy.PowerJoinSession`
/// (`GroupVoicePolicy.cs` 46, `1UL << 16`), which the pin's test asserts equal to
/// `(ulong)GroupPowers.JoinChat` (`GroupVoiceTests.cs` 98).
pub const JOIN_CHAT: u64 = 1 << 16;
/// OpenMetaverse `GroupPowers.SendNotices`, bit 42: "Send Notices to group".
/// `GroupsModule` tests it against the sender's own membership powers before it
/// stores a notice (`GroupsModule.cs` 440) and `GroupsService.AddGroupNotice`
/// tests it again before it writes (`GroupsService.cs` 888).
pub const SEND_NOTICES: u64 = 1 << 42;
/// OpenMetaverse `GroupPowers.ReceiveNotices`, bit 43. The fan-out tests it
/// against each member's own `AgentPowers` beside that member's `AcceptNotices`
/// (`GroupsModule.cs` 507), and it is one of the bits
/// `service::DEFAULT_EVERYONE_POWERS` already carries, so a member who has never
/// had a role edited holds it. Measured on the pin's own OpenMetaverse assembly
/// (`OpenMetaverse.Types` 1.2.9), whose `MemberVisible` (bit 47),
/// `GroupBanAccess` (bit 51) and `SendNotices` (bit 42) answer to the same
/// program as [`MEMBER_VISIBLE`], [`GROUP_BAN_ACCESS`] and [`SEND_NOTICES`].
pub const RECEIVE_NOTICES: u64 = 1 << 43;

/// `GroupRules.OwnerRoleOf` (`GroupRules.cs` 153-158): the group's own owners
/// role, or nil when the row has none or its text is not an id. The pin parses
/// the text with `UUID.TryParse`, so the acceptance is [`omv_uuid`]'s — ASCII
/// space padding and compact hex included — and not `Uuid::parse_str`'s, which
/// refuses both.
///
/// `service.rs` renders the same column into a group record through
/// [`super::model::omv_uuid_ctor`], the constructor's mirror, so the two paths
/// over one column answer a text differently on purpose: a padded or compact
/// owner id is the owners role here and nil there, and an owner id with a tail
/// is the owners role there and nil here. That is the pin's own pair of calls
/// and not a defect in either: `GroupRules.OwnerRoleOf` 155 reads with
/// `UUID.TryParse` and feeds `PowersOf`, while
/// `GroupsService._GroupDataToRecord` 1179 reads with `new UUID(...)` and
/// feeds the record's `OwnerRoleID` field. A padded owner id is the owners role
/// here and `AllPowers` follows in [`powers_of`].
pub fn owner_role_of(group: Option<&GroupData>) -> Uuid {
    group
        .and_then(|data| data.data.get("OwnerRoleID"))
        .map_or(Uuid::nil(), |text| omv_uuid(text))
}

/// `GroupRules.PowersOf` (`GroupRules.cs` 161-175): the abilities of the roles
/// held. The owners role answers every bit whatever its stored mask, and a role
/// whose id is not among `roles` contributes nothing.
///
/// The owners-role test is `if (!ownerRoleID.IsZero() && r.RoleID == ownerRoleID)`
/// at 168, and the guard is half of it: `OwnerRoleOf` (153-158) answers
/// `UUID.Zero` for a row with no `OwnerRoleID` or one whose text is not an id,
/// and a zero owner id must match no held role, or every member of such a group
/// would answer `AllPowers`. `Uuid::is_nil` is the same byte comparison
/// OpenMetaverse's `IsZero` makes, so the two agree on what zero is.
pub fn powers_of(held: &[RoleMembershipData], roles: &[RoleData], owner_role_id: Uuid) -> u64 {
    let mut powers = 0u64;
    for entry in held {
        if !owner_role_id.is_nil() && entry.role_id == owner_role_id {
            return ALL_POWERS;
        }
        if let Some(role) = roles.iter().find(|role| role.role_id == entry.role_id)
            && let Some(text) = role.data.get("Powers")
            && let Ok(value) = parse_u64(text)
        {
            powers |= value;
        }
    }
    powers
}

/// The rules for one avatar in one group (`GroupRules.cs` 50-94), from the
/// three reads `GroupRules.For` makes. The owners role id, the group's role
/// list and the held role ids are what the write paths' rules read; the role
/// list is kept because `ForOther` (71-77) reuses the list `For` already read
/// instead of reading it again — behind an `Arc` where C# shares the array
/// reference, because a `BAN` runs `ForOther` once per entry and the pin's
/// sharing copies nothing per entry. The two members that would read it for
/// their own answer (`IsMember` 82 and `RoleExists` 91) have no caller at the
/// pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    exists: bool,
    group_id: Uuid,
    owner_role_id: Uuid,
    roles: Arc<[RoleData]>,
    held: Vec<Uuid>,
    powers: u64,
}

impl Rules {
    /// `GroupRules.For` (`GroupRules.cs` 60-68). A missing group gives an
    /// avatar with no abilities, and the pin returns before reading the group's
    /// roles or the avatar's held roles, so this does too: an orphaned
    /// `os_groups_rolemembership` row of a group that has no row answers no
    /// ability here, as it answers none at the pin. An existing group with an
    /// empty agent id reads no roles (66).
    pub async fn for_agent(
        store: &GroupsStoreBackend,
        group_id: Uuid,
        agent_id: &str,
    ) -> Result<Self, StoreError> {
        let Some(group) = store.retrieve_group(group_id).await? else {
            return Ok(Self::new(
                false,
                group_id,
                Uuid::nil(),
                Arc::from(Vec::new()),
                Vec::new(),
                0,
            ));
        };
        let owner_role_id = owner_role_of(Some(&group));
        let roles = store.retrieve_roles(group_id).await?;
        let held = if agent_id.is_empty() {
            Vec::new()
        } else {
            store.retrieve_member_roles(group_id, agent_id).await?
        };
        // `GroupRules.For` 67 keeps only the rows the store answered; the
        // Ferroan store never answers a null row, so the two sets are equal.
        let powers = if held.is_empty() {
            0
        } else {
            powers_of(&held, &roles, owner_role_id)
        };
        Ok(Self::new(
            true,
            group_id,
            owner_role_id,
            Arc::from(roles),
            held.iter().map(|entry| entry.role_id).collect(),
            powers,
        ))
    }

    /// `GroupRules.ForOther` (`GroupRules.cs` 71-77): the same rules for
    /// another avatar of the same group, reading only that avatar's held roles
    /// and reusing the group and the role list `for_agent` already read. A
    /// missing group or an empty agent id reads no roles, so the powers are
    /// zero.
    pub async fn for_other(
        &self,
        store: &GroupsStoreBackend,
        agent_id: &str,
    ) -> Result<Self, StoreError> {
        if !self.exists || agent_id.is_empty() {
            return Ok(Self::new(
                self.exists,
                self.group_id,
                self.owner_role_id,
                self.roles.clone(),
                Vec::new(),
                0,
            ));
        }
        let held = store.retrieve_member_roles(self.group_id, agent_id).await?;
        let powers = if held.is_empty() {
            0
        } else {
            powers_of(&held, &self.roles, self.owner_role_id)
        };
        Ok(Self::new(
            self.exists,
            self.group_id,
            self.owner_role_id,
            self.roles.clone(),
            held.iter().map(|entry| entry.role_id).collect(),
            powers,
        ))
    }

    fn new(
        exists: bool,
        group_id: Uuid,
        owner_role_id: Uuid,
        roles: Arc<[RoleData]>,
        held: Vec<Uuid>,
        powers: u64,
    ) -> Self {
        Self {
            exists,
            group_id,
            owner_role_id,
            roles,
            held,
            powers,
        }
    }

    /// `GroupRules.GroupExists` (`GroupRules.cs` 79).
    pub fn group_exists(&self) -> bool {
        self.exists
    }

    /// The owners role id the rules read at `GroupRules.cs` 55, which
    /// `For` assigns from `OwnerRoleOf`. `service.rs` needs it where the pin
    /// re-reads the column itself — `UpdateGroupRole`'s owners-role branch
    /// (523) parses `group.Data["OwnerRoleID"]` again — so the port exposes
    /// the same value instead of a second read.
    pub fn owner_role_id(&self) -> Uuid {
        self.owner_role_id
    }

    // `GroupRules.IsMember` (`GroupRules.cs` 82) has no caller at the pin and
    // is not ported; `docs/found/Q33e.md` records it.

    /// `GroupRules.IsOwner` (`GroupRules.cs` 84).
    pub fn is_owner(&self) -> bool {
        !self.owner_role_id.is_nil() && self.holds(self.owner_role_id)
    }

    /// `GroupRules.Holds` (`GroupRules.cs` 86).
    pub fn holds(&self, role_id: Uuid) -> bool {
        self.held.contains(&role_id)
    }

    /// `GroupRules.Has` (`GroupRules.cs` 89): every bit of `power` is held.
    pub fn has(&self, power: u64) -> bool {
        self.powers & power == power
    }

    // `GroupRules.RoleExists` (`GroupRules.cs` 91) has no caller at the pin
    // and is not ported; `docs/found/Q33e.md` records it.

    /// `GroupRules.CanManageBans` (`GroupRules.cs` 94), "Manage ban list".
    pub fn can_manage_bans(&self) -> bool {
        self.has(GROUP_BAN_ACCESS)
    }

    /// `GroupRules.CanAssign` (`GroupRules.cs` 101-108): anyone may for
    /// Everyone; only an owner for the owners role; otherwise
    /// "Assign Members to Any Role" (`AssignMember`), or "Assign Members to
    /// Assigner's Roles" (`AssignMemberLimited`) for a role the assigner holds.
    pub fn can_assign(&self, role_id: Uuid) -> bool {
        if role_id.is_nil() {
            return true;
        }
        if role_id == self.owner_role_id {
            return self.is_owner();
        }
        self.has(ASSIGN_MEMBER) || (self.has(ASSIGN_MEMBER_LIMITED) && self.holds(role_id))
    }

    /// `GroupRules.CanRemoveFromRole` (`GroupRules.cs` 115-122): nobody leaves
    /// Everyone but by leaving the group; an owner leaves the owners role only
    /// by their own hand; any other role needs "Remove Members from Roles"
    /// (`RemoveMember`).
    pub fn can_remove_from_role(&self, role_id: Uuid, is_self: bool) -> bool {
        if role_id.is_nil() {
            return false;
        }
        if role_id == self.owner_role_id {
            return is_self;
        }
        self.has(REMOVE_MEMBER)
    }

    /// `GroupRules.CanEject` (`GroupRules.cs` 129-136): anyone may leave;
    /// ejecting someone else needs `Eject`, never reaches an owner, and, unless
    /// the ejector is an owner, only reaches a member in no role but Everyone.
    pub fn can_eject(&self, member: &Rules, is_self: bool) -> bool {
        if is_self {
            return true;
        }
        if !self.has(EJECT) || member.is_owner() {
            return false;
        }
        self.is_owner() || member.held.iter().all(|role_id| role_id.is_nil())
    }

    /// `GroupRules.MayChangeGroup` (`GroupRules.cs` 143-144): the group's
    /// identity needs `ChangeIdentity`; enrollment and fee need `ChangeOptions`.
    pub fn may_change_group(&self) -> (bool, bool) {
        (self.has(CHANGE_IDENTITY), self.has(CHANGE_OPTIONS))
    }

    /// `GroupRules.MayChangeRole` (`GroupRules.cs` 150-151): a role's name,
    /// description and title need `RoleProperties`; its abilities need
    /// `ChangeActions`.
    pub fn may_change_role(&self) -> (bool, bool) {
        (self.has(ROLE_PROPERTIES), self.has(CHANGE_ACTIONS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pin's own `GroupPowers` values, read out of the shipped assembly and
    /// recorded in `docs/found/Q33d.md`, which carries the 52 names the dump
    /// printed. These literals are the constants' own bits written out, so what
    /// they pin is that the constants keep their values and not that the values
    /// are the pin's; that half is the dump and the recorded replay, and both
    /// bits now have their replay half: the seed's `Public` role carries
    /// exactly `1 << 47` and `retain_visible` filters roles on it, so
    /// `role members outsider` pins `MEMBER_VISIBLE`, and the seed's `Bans`
    /// role carries exactly `1 << 51` and nothing of its holder's past
    /// Everyone, so `bans holder allowed` is answered only by a build whose
    /// `GROUP_BAN_ACCESS` is that bit. Both mutations are measured in the found
    /// record: `1 << 46` turns `role members outsider` red and `1 << 50` turns
    /// `bans holder allowed` red. `ALL_POWERS` has no literal here because
    /// `u64::MAX` is its own definition and an equality against it can never
    /// fail; the pin's `AllPowers` (`GroupRules.cs` 42) is what
    /// `the_owners_role_answers_every_bit_from_a_zero_mask` and the replay's
    /// owners-role steps pin.
    #[test]
    fn the_two_powers_the_reads_name_are_the_pins_bits() {
        assert_eq!(MEMBER_VISIBLE, 140_737_488_355_328);
        assert_eq!(GROUP_BAN_ACCESS, 2_251_799_813_685_248);
    }

    /// `GroupRules.OwnerRoleOf` 155 parses with `UUID.TryParse`, so the column
    /// answers every spelling that one accepts and nil for the rest — compact
    /// hex and space padding included, which `Uuid::parse_str` refuses. The
    /// column is a `Data` key and never a declared field, so the store does not
    /// normalise it on the way here.
    #[test]
    fn owner_role_reads_the_groups_own_column() {
        let owner = Uuid::from_u128(7);
        for text in [
            owner.to_string(),
            owner.simple().to_string(),
            format!("  {}  ", owner),
        ] {
            let mut data = std::collections::BTreeMap::new();
            data.insert("OwnerRoleID".to_string(), text.clone());
            let group = GroupData {
                group_id: Uuid::from_u128(1),
                data,
            };
            assert_eq!(owner_role_of(Some(&group)), owner, "{text}");
        }
        for text in [
            "",
            "not-a-uuid",
            "{00000000-0000-0000-0000-000000000007}",
            "\t00000000-0000-0000-0000-000000000007",
            "urn:uuid:00000000-0000-0000-0000-000000000007",
        ] {
            let mut data = std::collections::BTreeMap::new();
            data.insert("OwnerRoleID".to_string(), text.to_string());
            let group = GroupData {
                group_id: Uuid::from_u128(1),
                data,
            };
            assert_eq!(owner_role_of(Some(&group)), Uuid::nil(), "{text}");
        }
        assert_eq!(owner_role_of(None), Uuid::nil());
    }

    /// `GroupRules.PowersOf` 168-169: the owners role answers every bit even
    /// when its stored mask is zero, which is how `fixtures/group-memberships`
    /// describes East's Owners role.
    #[test]
    fn the_owners_role_answers_every_bit_from_a_zero_mask() {
        let owner = Uuid::from_u128(0x20);
        let mut mask = std::collections::BTreeMap::new();
        mask.insert("Powers".to_string(), "0".to_string());
        let roles = vec![RoleData {
            group_id: Uuid::nil(),
            role_id: owner,
            data: mask,
        }];
        let held = vec![RoleMembershipData {
            group_id: Uuid::nil(),
            role_id: owner,
            principal_id: "a".to_string(),
        }];
        assert_eq!(powers_of(&held, &roles, owner), ALL_POWERS);
    }

    /// The other half of `GroupRules.cs` 168: a group whose row names no
    /// `OwnerRoleID`, or names one that is not an id, has a zero owners role,
    /// and a zero owners role must match no held role. Without the guard such a
    /// group's members holding its zero-valued Everyone role would answer
    /// `AllPowers`, and `CanManageBans` would follow from that.
    ///
    /// No other test in this module holds a role whose id is nil, so dropping
    /// the guard leaves all of them green; this one is the only thing that pins
    /// the conjunct. The fixture cannot carry the case, because a group with no
    /// `OwnerRoleID` would change every reply that lists groups and the
    /// recorded bytes are the row's evidence.
    #[test]
    fn a_nil_owner_role_id_matches_no_held_role() {
        let mut mask = std::collections::BTreeMap::new();
        mask.insert("Powers".to_string(), "8".to_string());
        let roles = vec![RoleData {
            group_id: Uuid::nil(),
            role_id: Uuid::nil(),
            data: mask,
        }];
        let held = vec![RoleMembershipData {
            group_id: Uuid::nil(),
            role_id: Uuid::nil(),
            principal_id: "a".to_string(),
        }];
        // A nil owner id matches the nil held role's mask and nothing else.
        assert_eq!(powers_of(&held, &roles, Uuid::nil()), 8);
        // The same held role against a real owner is still not the owners role.
        assert_eq!(powers_of(&held, &roles, Uuid::from_u128(0x20)), 8);
        // And the nil owner id does not turn a non-nil held role into an owner.
        let other = RoleMembershipData {
            group_id: Uuid::nil(),
            role_id: Uuid::from_u128(0x20),
            principal_id: "a".to_string(),
        };
        assert_eq!(powers_of(&[other], &roles, Uuid::nil()), 0);
    }

    /// A role the group does not have contributes nothing, and a mask that is
    /// not an unsigned integer contributes nothing rather than refusing.
    #[test]
    fn an_unknown_or_unparsable_mask_contributes_nothing() {
        let mut bad = std::collections::BTreeMap::new();
        bad.insert("Powers".to_string(), " 8 ".to_string());
        let mut worse = std::collections::BTreeMap::new();
        worse.insert("Powers".to_string(), "-1".to_string());
        let roles = vec![
            RoleData {
                group_id: Uuid::nil(),
                role_id: Uuid::from_u128(1),
                data: bad,
            },
            RoleData {
                group_id: Uuid::nil(),
                role_id: Uuid::from_u128(2),
                data: worse,
            },
        ];
        let held = vec![
            RoleMembershipData {
                group_id: Uuid::nil(),
                role_id: Uuid::from_u128(1),
                principal_id: "a".to_string(),
            },
            RoleMembershipData {
                group_id: Uuid::nil(),
                role_id: Uuid::from_u128(2),
                principal_id: "a".to_string(),
            },
            RoleMembershipData {
                group_id: Uuid::nil(),
                role_id: Uuid::from_u128(3),
                principal_id: "a".to_string(),
            },
        ];
        assert_eq!(powers_of(&held, &roles, Uuid::nil()), 8);
        // `UInt64.TryParse` on .NET 10 accepts the leading `+` and a signed
        // zero, and overflows on a negative non-zero magnitude. The twenty-eight
        // spellings and the two cultures are in `model::parse_u64`'s doc.
        assert_eq!(parse_u64("+8"), Ok(8));
        assert_eq!(parse_u64("+0"), Ok(0));
        assert_eq!(parse_u64("-0"), Ok(0));
        assert_eq!(parse_u64("-00"), Ok(0));
        assert_eq!(parse_u64(" 8 "), Ok(8));
        assert_eq!(parse_u64("8\t"), Ok(8));
        assert_eq!(parse_u64("-8"), Err(()));
        assert_eq!(parse_u64("-9223372036854775808"), Err(()));
        assert_eq!(parse_u64("- 0"), Err(()));
        assert_eq!(parse_u64("+ 8"), Err(()));
        assert_eq!(parse_u64("8.0"), Err(()));
        assert_eq!(parse_u64(""), Err(()));
    }
}
