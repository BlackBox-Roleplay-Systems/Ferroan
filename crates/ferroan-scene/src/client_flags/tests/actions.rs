// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

use super::*;
use crate::object_owner::{DeedContext, can_deed_object};
use crate::object_permissions::{ActionPermissions, ObjectAction::*, PresenceState};
use crate::parcels::Parcel;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Probe {
    root_grant: bool,
    part_grant: bool,
    service_member: Option<bool>,
    nil_parcel_group: bool,
    rez_elsewhere: bool,
    force_deny: bool,
    no_handler: bool,
    missing_object: bool,
    missing_presence: bool,
    pub(super) deleted_object: bool,
    deleted_presence: bool,
}

/// The deed gate's own inputs, recorded per case by the oracle's `deed` probe.
/// `nil_target` is the packet's `GroupID` zero, which a connected viewer can
/// send; `other_group` is a group the object does not name, which only the
/// module's 1206–1208 compares and which a bypass therefore skips;
/// `null_presence_client` is the third clause of `Scene.Permissions.cs` 1022, a
/// client whose `SceneAgent` is null while the client itself is not. The pin's
/// fourth clause, `sog is null`, has no Ferroan counterpart: `can_deed_object`
/// takes the root by reference and the frame answers the lookup before it
/// reaches the gate, so a case that asks for one is not replayed.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DeedProbe {
    nil_target: bool,
    other_group: bool,
    null_presence_client: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Decisions {
    can_rez: bool,
    can_edit: bool,
    can_move: bool,
    can_delete: bool,
    can_take: bool,
    can_link: bool,
    can_take_copy: bool,
    can_duplicate: bool,
    can_edit_by_id: bool,
    can_delete_by_id: bool,
    can_delink: bool,
    can_select_object: bool,
}

#[test]
fn twelve_object_decisions_match_pin8_case_by_case() {
    #[derive(Deserialize)]
    struct Parcels {
        parcels: Vec<Parcel>,
    }
    let mut land = serde_json::from_str::<Parcels>(include_str!(
        "../../../../../fixtures/regionstore/parcels.json"
    ))
    .unwrap()
    .parcels
    .remove(0);
    replay_cases(|case, target, mut viewer, administrator, _part| {
        let input = &case.input;
        let expected = &case.expected.decisions;
        let probe = &input.actions;
        if probe.no_handler {
            viewer.mode = PermissionMode::NoModule;
        }
        let presence = if probe.missing_presence {
            PresenceState::Missing
        } else if probe.deleted_presence {
            PresenceState::Deleted
        } else {
            PresenceState::Active
        };
        let permissions = ActionPermissions {
            script_editors_admins_only: false,
            agent: viewer.agent,
            is_god: viewer.is_god,
            mode: viewer.mode,
            membership: viewer.membership,
            // The replayed cache holds one pair and the replayed child carries
            // the root's group (`client_flags.rs` 479), so this filter keeps
            // every recorded answer: a case whose membership is another group's
            // (`member_of_other_group`, 335–341) never matched the addressed
            // part's group in `module_flags` either, and one whose membership
            // is the object's group matches both slots alike.
            part_membership: viewer
                .membership
                .filter(|(id, _)| *id == target.part.group_id),
            presence,
            administrator,
            bypass_value: !probe.force_deny,
            service_group_powers: &|group| {
                (group == input.membership_group(target.root.group_id)
                    && probe.service_member.unwrap_or(input.member))
                .then_some(input.powers)
            },
            friend_grant: &|grantee, owner| {
                owner == target.root.owner_id
                    && ((input.friend_can_modify && grantee == viewer.agent)
                        || (probe.root_grant && grantee == target.root.uuid)
                        || (probe.part_grant && grantee == target.part.uuid))
            },
        };
        land.group = if probe.nil_parcel_group {
            Uuid::nil()
        } else {
            Uuid::from_u128(3)
        };
        land.owner = if input.owns_land {
            viewer.agent
        } else if input.group_land {
            Uuid::from_u128(3)
        } else {
            Uuid::from_u128(5)
        };
        land.group_owned = input.group_land;
        land.flags = input.land_flags;
        let parcel = input.has_land.then_some(&land);
        let object = (!probe.missing_object).then_some(target);
        let name = &input.name;
        assert_eq!(
            permissions.can_rez(parcel.filter(|_| !probe.rez_elsewhere)),
            expected.can_rez,
            "{name}: canRez"
        );
        assert_eq!(
            permissions.can_select(object),
            expected.can_select_object,
            "{name}: canSelectObject"
        );
        for (label, action, observed) in [
            ("canEdit", Edit, expected.can_edit),
            ("canMove", Move, expected.can_move),
            ("canDelete", Delete, expected.can_delete),
            ("canTake", Take, expected.can_take),
            ("canLink", Link, expected.can_link),
            ("canTakeCopy", TakeCopy, expected.can_take_copy),
            ("canDuplicate", Duplicate(parcel), expected.can_duplicate),
            ("canEditById", EditById, expected.can_edit_by_id),
            ("canDeleteById", DeleteById, expected.can_delete_by_id),
            ("canDelink", Delink, expected.can_delink),
        ] {
            assert_eq!(
                permissions.allows(action, object),
                observed,
                "{name}: {label}"
            );
        }
    });
}

/// The gate `Q757`'s FIX reordered, compared against the pin's own recorded
/// answer for every case that asks it. The three bypass refusals are the point:
/// `PermissionsModule.cs` 1201 returns `m_bypassPermissionsValue` before the
/// facade's `Scene.Permissions.cs` 1022–1023 refusals run, so a port that asks
/// the module first answers true where the pin answers false, and `plan_deed`
/// then writes nil over the owner. `deed-bypass-nil-target-no-handler` fixes the
/// other end: with no handler subscribed the facade never reaches 1022 and
/// answers true at 1032, which is `PermissionMode::NoModule`.
/// `deed-bypass-foreign-group` is the case the FIX must *not* change — the group
/// compare is inside the module, after 1201, so bypass admits a group the object
/// does not name on both sides.
#[test]
fn the_deed_gate_matches_the_pin_case_by_case() {
    let mut compared = 0usize;
    replay_cases(|case, target, viewer, _administrator, _part| {
        let input = &case.input;
        let Some(deed) = input.deed.as_ref() else {
            return;
        };
        let probe = &input.actions;
        // `sog is null` (Scene.Permissions.cs 1022) is unrepresentable here: the
        // frame answers the lookup before it calls the gate, and the existing
        // frame case for a missing root is
        // `two_prims_of_one_linkset_count_once_and_an_id_the_region_lacks_is_skipped`.
        if probe.missing_object {
            return;
        }
        let expected = case
            .expected
            .deed_can_deed
            .unwrap_or_else(|| panic!("{}: the pin recorded no deed answer", input.name));
        let mut mode = viewer.mode;
        if probe.no_handler {
            mode = PermissionMode::NoModule;
        }
        let target_group = if deed.nil_target {
            Uuid::nil()
        } else if deed.other_group {
            // The oracle's `OtherGroup`, `00000000-0000-4000-8000-000000000005`.
            Uuid::from_u128(5)
        } else {
            target.root.group_id
        };
        let ctx = DeedContext {
            agent: viewer.agent,
            mode,
            bypass_value: !probe.force_deny,
            is_god: viewer.is_god,
            // The facade folds `client is null`, `client.SceneAgent is null` and
            // the frame's own missing presence into the one reading.
            present: !probe.missing_presence
                && !probe.deleted_presence
                && !deed.null_presence_client,
            memberships: &|group| {
                (group == input.membership_group(target.root.group_id)
                    && probe.service_member.unwrap_or(input.member))
                .then_some(input.powers)
            },
        };
        assert_eq!(
            can_deed_object(&ctx, target.root, &target.masks, target_group),
            expected,
            "{}: canDeedObject",
            input.name
        );
        compared += 1;
    });
    // Nine cases ask the gate and one of them asks for the pin's `sog is null`,
    // which has no counterpart here. Without this a fixture that stopped
    // carrying the probe would leave the test comparing nothing.
    assert_eq!(compared, 8, "the deed cases were not replayed");
}
