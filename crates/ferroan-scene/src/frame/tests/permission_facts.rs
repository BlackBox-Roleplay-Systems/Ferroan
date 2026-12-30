// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q876 (P5.116): the object-permission facts every handler reads through
//! [`Scene::permission_facts`], each fact witnessed by a case that turns red
//! when the fact is the one the handlers built by hand before it.
//!
//! Before Q876 twelve gates in `frame.rs` gathered these facts themselves and
//! each gathered them a little differently: eleven built an `ActionPermissions`
//! and the twelfth, `allows_permission_change`, hand-rolled the pin's
//! `CanEditObjectPerms` (1362–1388), which never reaches that struct. Five
//! facts were wrong or unreachable, and one case below turns red on each:
//!
//! - **the mode** was a fixed `PermissionMode::Enforce` at ten of the eleven
//!   handlers that build an `ActionPermissions`, so a region whose
//!   `[Permissions]` section carries
//!   `serverside_object_permissions = false` switched the parcel gates off and
//!   left every object gate enforcing. The pin installs one mode for the whole
//!   module (`PermissionsModule.cs` 158 sets `m_bypassPermissions`, and 81–82
//!   the `m_bypassPermissionsValue` it forces) and every gate reads it.
//! - **the group service's slot** was wired to the login membership map at nine
//!   of the eleven builders and to a closure answering `None` at the other two.
//!   The pin asks the service at the moment of the check
//!   (`GroupMemberPowers(groupID, userID, …)` 546–560 over
//!   `GroupsModule.GetMembershipData` 552) on its UUID overload and the
//!   client's own cache (`client.IsGroupMember` 569, `client.GetGroupPowers`
//!   572) on its presence overload, and the two disagree often enough that the
//!   oracle records a pair of cases for it — `group-shared-client-only` and
//!   `group-shared-service-only` below.
//! - **the friends' grant** was `no_friend_grant`, a helper answering `false`,
//!   at nine of the eleven builders and a hand-rolled closure at the other two.
//!   The pin's `IsFriendWithPerms` grant is read at 670 (UUID overload, asked at
//!   969), 670 again on the presence overload (asked at 1022), and on the two
//!   delete overloads with the object's own UUID as the grantee (1275, 1314 —
//!   TB96).
//! - **`with_target`'s `ActionTarget` always said `attachment: false`**, beside
//!   the pin's refusal of a worn object ahead of the group and everyone
//!   rights: 961–962 on the UUID overload, 1014–1015 on the presence one,
//!   1266 in `CanDeleteObject`, 1974 in `CanTakeObject` and 2014 in
//!   `CanTakeCopyObject`.
//! - **the client's cache slot** was `None` at [`Scene::allows_duplicate`],
//!   although `CanDuplicateObject` (1237–1254) reaches `GetObjectPermissions(sp,
//!   sog, false)` at 1245, the presence overload, which asks the **client's**
//!   cache at 1028 over `client.IsGroupMember` 569 and `client.GetGroupPowers`
//!   572 and never the group service. A member of the object's own group read
//!   the everyone masks where the pin reads the group's, and `can_copy` — Copy,
//!   and Transfer when the agent is not the owner — then refused a copy the pin
//!   allows.
//!
//! The two `Request::Attach` and `Inbound::DeleteRights` stamps of the
//! group-service copy are witnessed beside the source split, because a copy
//! that no door fills would refuse every group right in production — the
//! regression this file exists to keep out.
//!
//! Every expectation is read off the pin's C# at the line the case names, at
//! Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and the recorded cases
//! below are replayed from `fixtures/permissions/objects.json`, whose
//! `revision` is that pin. The scenes are the hand-built ones
//! [`crate::parcels::ParcelMap::test_cover`], [`StoredScene::admit`] and the
//! `Request::Attach` post [`viewer`] make: no frame thread runs, so one post
//! is one gate call.

use super::*;
use std::sync::atomic::AtomicU32;

use crate::group_powers::{GROUP_POWERS_JOBS, GroupPowersJob};
use serde::Deserialize;

/// The acting viewer, the stranger who owns the objects, the group the parcel
/// and the linkset name, and the estate the parcel cover belongs to. None of
/// the four is an administrator: [`Scene::is_administrator`] reads the parcel
/// map's installed callback and these scenes install none, so the privileged
/// arm of every gate stays closed and a case cannot pass by accident. The
/// duplicate case below adds a second viewer and a second group, and neither is
/// an administrator either.
const AGENT: Uuid = Uuid::from_u128(876_001);
const OWNER: Uuid = Uuid::from_u128(876_002);
const GROUP: Uuid = Uuid::from_u128(876_003);
const ESTATE: Uuid = Uuid::from_u128(876_004);
const OTHER_AGENT: Uuid = Uuid::from_u128(876_005);
const OTHER_GROUP: Uuid = Uuid::from_u128(876_006);

/// The root's and the child's UUIDs. The child's is the oracle's own
/// (`client_flags.rs` gives the observed child `Uuid::from_u128(4)`), which is
/// what makes `object-grant-child`'s grant land on the addressed part.
const ROOT_UUID: Uuid = Uuid::from_u128(1);
const CHILD_UUID: Uuid = Uuid::from_u128(4);

/// Where the viewer arrives, and where the rez gate is asked.
const SEAT: [f32; 3] = [128.0, 128.0, 25.0];

/// The `PermissionsModule.cs` words `CanRezObject` (1789–1821) reads, which
/// `object_permissions.rs` holds privately: `CREATE_OBJECTS` is `1 << 6` (71),
/// `CREATE_GROUP_OBJECTS` is
/// `1 << 26` (72) and `ALLOW_REZ` is `1 << 25` (70).
const CREATE_OBJECTS: u32 = 1 << 6;
const CREATE_GROUP_OBJECTS: u32 = 1 << 26;
const ALLOW_REZ: u64 = 1 << 25;

/// A group-service copy that answers with [`ALLOW_REZ`], so a parcel carrying
/// [`CREATE_GROUP_OBJECTS`] admits and the gate's answer turns on the copy
/// alone.
fn rezzing() -> HashMap<Uuid, u64> {
    let mut groups = HashMap::new();
    groups.insert(GROUP, ALLOW_REZ);
    groups
}

/// The same answer in the shape a script rez carries it: the region's worker
/// fetches the owner's memberships as an ordered map
/// (`ferroan-region`'s `GroupsClient::memberships`) and the frame reads it for
/// one UUID. Key presence is the membership and the mask carries the rights, the
/// reading `PermissionsModule.IsGroupMember` (530–544) depends on.
fn granting() -> BTreeMap<Uuid, u64> {
    [(GROUP, ALLOW_REZ)].into()
}

/// A hand-built region: one 256 m parcel under [`ESTATE`], optionally owned by
/// [`GROUP`] and carrying `flags`, and one admitted linkset of `parts` parts —
/// one is a root alone, two is a root and the child — under `owner` in `group`,
/// carrying the four mask words `masks` names (base, owner, group, everyone)
/// and `flags` the part flags. Returns the scene and the local ids, root first,
/// which [`StoredScene::admit`] assigns in part order.
///
/// The shape is the `region` builder in `deed_object.rs` beside this one and
/// the same three builders: a parcel cover, an admitted linkset, and a viewer.
/// The masks are the fixture's own words where a case needs a known effective
/// set, and `LinksetPermissions::from_parts` folds them the way the oracle's
/// `expected.effective*Mask` rows record.
fn region(
    flags: u32,
    group_parcel: bool,
    owner: Uuid,
    group: Uuid,
    parts: u32,
    masks: [u32; 4],
) -> (Scene, Vec<u32>) {
    let mut parcels = crate::parcels::ParcelMap::test_cover(ESTATE, flags);
    if group_parcel {
        parcels.set_group(group);
    }
    let mut scene = scene_with(&Arc::new(parcels));
    scene.permission_mode = PermissionMode::Enforce;
    scene.objects = admitted(owner, group, parts, masks);
    let ids = (200..200 + parts).collect();
    (scene, ids)
}

/// One admitted linkset of `parts` parts under `owner` in `group`.
fn admitted(owner: Uuid, group: Uuid, parts: u32, masks: [u32; 4]) -> Arc<StoredScene> {
    admitted_with_child_group(owner, group, group, parts, masks)
}

/// The same linkset with the child under another group. A part's `group_id` is
/// per-part data in both stores the scene reads — the schema's own
/// `SceneGroupID` column, read per part row at
/// `crates/ferroan-scene/src/objects.rs` 2656, and an archive item's own group
/// at `iar/items.rs` 415–418 — so a linkset restored from storage can hold a
/// child under another group even though every in-scene writer sets the parts
/// alike today (`link.rs` 1307 and 1325 through `copy_part`'s write at 1398,
/// `inventory_rez.rs` `set_group` 991–996), and the pin reads the addressed
/// part's where it reads the part's rather than the group's
/// (`PermissionsModule.cs` 832).
fn admitted_with_child_group(
    owner: Uuid,
    root_group: Uuid,
    child_group: Uuid,
    parts: u32,
    masks: [u32; 4],
) -> Arc<StoredScene> {
    let mut built = Vec::new();
    for index in 0..parts {
        let mut part = crate::xml::blank_part();
        part.uuid = if index == 0 { ROOT_UUID } else { CHILD_UUID };
        part.link_num = if index == 0 {
            i32::from(parts > 1)
        } else {
            index as i32 + 1
        };
        part.name = format!("q876-{index}");
        part.group_position = SEAT;
        part.owner_id = owner;
        part.group_id = if index == 0 { root_group } else { child_group };
        part.flags = PART_FLAGS;
        part.base_mask = masks[0];
        part.owner_mask = masks[1];
        part.group_mask = masks[2];
        part.everyone_mask = masks[3];
        built.push(part);
    }
    let mut next = 200u32;
    Arc::new(StoredScene::admit(
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: built,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        || {
            let id = next;
            next += 1;
            id
        },
    ))
}

/// The part flags every scene here carries: the fixture's own 1024, which is
/// what its `effective*Mask` rows were recorded against.
const PART_FLAGS: u32 = 1024;

/// One viewer attached over the scene's first object with `rights` on its link
/// and arrived over [`SEAT`].
///
/// The attach is the first of the two doors that fill the group-service copy:
/// `frame.rs`'s `Request::Attach` arm stamps it from `link.rights.groups`, the
/// map the region's arrival fetch went into (`ferroan-region`'s
/// `circuit_dispatch.rs` 766–778, 894–897), exactly as it does in production.
/// The returned feed is dropped by every caller that only asks a gate.
fn viewer(scene: &mut Scene, agent: Uuid, rights: DeleteRights) {
    viewer_with_god(scene, agent, rights, crate::GodController::default());
}

/// [`viewer`] with the controller the region's attach builds for one case's god
/// keys (`ferroan-region`'s `staff.rs` `god_controller`, over
/// `GodController.cs` 114–129), which is what the door reads for the
/// presence-shaped gates since Q876's third review finding. The default is the
/// zero controller every case that reads no god mark carries; a case that does
/// reads one passes it here so the attach publishes the same controller to the
/// frame's mirror that the door later reads off the link.
fn viewer_with_god(
    scene: &mut Scene,
    agent: Uuid,
    rights: DeleteRights,
    god: crate::GodController,
) {
    let feed = Arc::new(ViewerFeed::with_objects(
        scene.board.clone(),
        Arc::clone(&scene.objects),
    ));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(true)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights,
        god,
    };
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::Attach { agent, link, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    arrive_in(scene, agent, SEAT);
}

/// A viewer holding `groups` in the login membership map and `friends` in the
/// friends' set. `friends` is keyed the way the pin's delete overloads key it —
/// an object UUID — which is the narrowing
/// [D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md)
/// records as Q862's to widen.
fn member(scene: &mut Scene, agent: Uuid, groups: HashMap<Uuid, u64>, friends: &[Uuid]) {
    let rights = DeleteRights {
        groups,
        friend_roots: friends.iter().copied().collect(),
    };
    viewer(scene, agent, rights);
}

/// [`member`] with the controller [`viewer_with_god`] builds.
fn member_with_god(
    scene: &mut Scene,
    agent: Uuid,
    groups: HashMap<Uuid, u64>,
    friends: &[Uuid],
    god: crate::GodController,
) {
    let rights = DeleteRights {
        groups,
        friend_roots: friends.iter().copied().collect(),
    };
    viewer_with_god(scene, agent, rights, god);
}

/// The mask words a stranger gets nothing from: the owner holds transfer and
/// modify, the group and everyone hold nothing, so every gate below refuses on
/// the masks alone and turns only on the fact under test.
const STRANGER_GETS_NOTHING: [u32; 4] = [0x9E000, 0x9E000, 0, 0];

/// The mask words of the fixture's `group-shared-client-only`: the group holds
/// modify and the effective group-or-everyone set therefore does, which is what
/// makes the worn-object case below admit under the old `attachment: false`.
const GROUP_HOLDS_MODIFY: [u32; 4] = [0x9E000, 0x9E000, 0x4000, 0];

/// The mask words of a group that holds Copy. `LinksetPermissions::from_parts`
/// folds the group word into `group_or_everyone` and leaves `everyone` holding
/// the owner's Transfer alone, so a member of the object's group reads Copy and
/// Transfer and copies where a stranger, reading `everyone`, reads no Copy at
/// all: the split the duplicate gate's cache slot turns on.
const GROUP_HOLDS_COPY: [u32; 4] = [0x9E000, 0x9E000, 0x9E000, 0];

/// A membership cache naming one group. The powers word is a marker and never
/// read by the case below: the object is not deeded, so
/// `ActionPermissions::object_mask`'s member arm turns on whether the cache
/// names the group at all and not on the powers it answered.
fn membership_of(group: Uuid) -> HashMap<Uuid, u64> {
    let mut groups = HashMap::new();
    groups.insert(group, 1);
    groups
}

/// The parcel under [`SEAT`], resolved the way the duplicate's own caller does:
/// at the source group's position, and `None` where no parcel is there, which
/// `CanRezObject` refuses.
fn seat_parcel(scene: &Scene) -> Option<&crate::parcels::Parcel> {
    scene
        .parcels
        .as_ref()
        .and_then(|parcels| parcels.at_metres(SEAT[0], SEAT[1]))
}

/// The mode the region installed switches the gates, at
/// [`Scene::allows_edit`].
///
/// Ten of the eleven `ActionPermissions` builders hardcoded
/// `PermissionMode::Enforce` beside the field the region writes with
/// [`TerrainFrame::set_edit_permissions`], so a
/// `[Permissions]` section with `serverside_object_permissions = false` — the
/// setting that puts the module in bypass (`PermissionsModule.cs` 158) — left
/// every object gate enforcing. Both arms of the setting are recorded in the
/// fixture: `permissions-bypassed` (bypass, every decision true) and
/// `unregistered-handler-missing-object` (no module, every decision true but
/// the selection one). Red on the old code at both ends: it enforced.
///
/// The twelfth gate is driven here too. `allows_permission_change` never
/// reaches `ActionPermissions` — the pin's `CanEditObjectPerms` (1362–1388)
/// hand-rolls its own terms — so it takes the door's `mode()` and
/// `bypass_value()` accessors and is the only reader of either, and a gate that
/// stopped reading the region's mode left every other case in this file green.
#[test]
fn the_region_mode_switches_the_object_gates_off() {
    let (mut scene, ids) = region(0, false, OWNER, GROUP, 1, STRANGER_GETS_NOTHING);
    member(&mut scene, AGENT, HashMap::new(), &[]);
    scene.permission_mode = PermissionMode::Enforce;
    assert!(
        !scene.allows_edit(AGENT, ids[0]),
        "the masks give a stranger nothing to enforce"
    );
    assert!(
        !scene.allows_permission_change(AGENT, ids[0]),
        "and the twelfth gate refuses a stranger on the region's own mode"
    );

    scene.permission_mode = PermissionMode::Bypass;
    assert!(
        scene.allows_edit(AGENT, ids[0]),
        "bypass answers the console's value before any mask is read"
    );
    assert!(
        scene.allows_by_id(AGENT, ids[0], ObjectAction::EditById),
        "and the by-id actions take it too"
    );
    assert!(
        scene.allows_permission_change(AGENT, ids[0]),
        "the twelfth gate reads the same value at 1365, ahead of every term"
    );

    scene.permission_mode = PermissionMode::NoModule;
    assert!(
        scene.allows_edit(AGENT, ids[0]),
        "a region with no permissions module answers true for every agent"
    );
    assert!(
        scene.allows_permission_change(AGENT, ids[0]),
        "and the twelfth gate answers true with no module at all"
    );
}

/// The group service's copy answers the rez gate and the login map does not,
/// at [`Scene::can_rez_at`] — the one gate that reads the service slot with no
/// target at all, so it witnesses the source and the stamp together.
///
/// The pin asks `GroupsModule.GetMembershipData` at 552 through
/// `GroupMemberPowers(groupID, userID, …)` 546–560, and `CanRezObject` reaches
/// it at 1814 and 1816. The two doors fill the copy: the attach stamps it from
/// the arrival's fetch, and `Inbound::DeleteRights` refreshes it on a role
/// change (`frame/inbound.rs` 1443). Red on the old code at every step — it
/// had no copy, and read the login map, which this scene leaves empty.
#[test]
fn the_group_service_copy_answers_the_rez_gate_and_not_the_login_map() {
    let (mut scene, _ids) = region(
        CREATE_GROUP_OBJECTS,
        true,
        OWNER,
        GROUP,
        1,
        STRANGER_GETS_NOTHING,
    );
    // The parcel belongs to the group and carries `CreateGroupObjects`, so
    // `can_rez` asks the service slot whether this agent is a member at all
    // (`object_permissions.rs` 177–179).
    member(&mut scene, AGENT, HashMap::new(), &[]);
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the parcel's group is named, so the answer turns on the copy"
    );

    // The attach stamped an empty copy: the viewer's own link carried no
    // membership, which is what the region's arrival fetch left it with for an
    // agent in no group. A role change then pushes the group through the stamp
    // both doors call.
    scene.note_group_powers(AGENT, &rezzing());
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "the copy answers what the service answered"
    );

    // The login map is still empty, and the gate still answers from the copy:
    // the two sources are separate slots and the rez gate reads the service's.
    assert!(
        scene.viewers[&AGENT].link.rights.groups.is_empty(),
        "the login map stays empty"
    );
    assert!(scene.can_rez_at(AGENT, SEAT));

    // The other door, as the region posts it: the rights push carries the
    // group service's new answer and refreshes the copy beside the link it
    // installs (`frame/inbound.rs` 1443). Taking the group away takes the
    // right with it.
    apply(
        Inbound::DeleteRights {
            agent: AGENT,
            rights: DeleteRights::default(),
        },
        &mut scene,
    );
    assert!(
        scene.viewers[&AGENT].link.rights.groups.is_empty(),
        "the push installs the rights it carries"
    );
    assert!(!scene.can_rez_at(AGENT, SEAT));
}

/// The copy dies with its viewer, as the pin's connector does for an agent it
/// forgets (`RemoteConnectorCacheWrapper.cs` 137, `ForgetAgent`).
///
/// A copy that outlived its viewer would answer for an agent who has left, and
/// the departure path removes it beside the presence for the reason
/// [D203](../../../../../docs/decisions/D203-the-sit-claims-map.md) gives the
/// sit claims. Red on the old code, which had no copy to remove.
#[test]
fn the_group_powers_copy_dies_with_its_viewer() {
    let (mut scene, _ids) = region(
        CREATE_GROUP_OBJECTS,
        true,
        OWNER,
        GROUP,
        1,
        STRANGER_GETS_NOTHING,
    );
    let rights = DeleteRights {
        groups: rezzing(),
        ..Default::default()
    };
    viewer(&mut scene, AGENT, rights);
    assert!(scene.can_rez_at(AGENT, SEAT));
    assert!(
        scene.group_powers.contains_key(&AGENT),
        "the attach stamped a copy"
    );

    let (reply, _stored) = pending();
    assert!(answer(
        Request::Remove {
            agent: AGENT,
            owner: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    assert!(
        !scene.group_powers.contains_key(&AGENT),
        "the departure drops the copy beside the viewer"
    );
    assert!(!scene.can_rez_at(AGENT, SEAT));
}

/// The group-service answer a script rez carries reaches the rez gate for an
/// owner who is not in the region, and is read alone ([`Scene::can_rez_at_with`],
/// Q876's second review finding).
///
/// The pin's `Scene.RezObject` hands `PermissionsModule.CanRezObject` the source
/// part's `OwnerID` (`Scene.Inventory.cs` 3498) and 1814 asks
/// `IsGroupMember(landdata.GroupID, userID, 0)` through
/// `GroupMemberPowers(groupID, userID, …)` 535 — a UUID service call that reads
/// no presence and no client cache. So a group-deeded parcel admits a rez by an
/// owner who logged out, and the viewer-keyed copy the other door reads cannot
/// answer it: it holds data for viewers alone and departure drops it (the case
/// above). Red on the code before the finding, which had the script path call
/// [`Scene::can_rez_at`] and so deny the offline owner.
///
/// The last two assertions are the other half of the fix: the carried answer is
/// the whole answer and not a fallback, in either direction. A viewer the copy
/// refuses is admitted by a carried grant, and a viewer the copy admits is
/// refused by an empty carried map — a service that says no is the pin's no
/// (549–550), whatever an older copy holds.
#[test]
fn the_carried_group_answer_reaches_the_rez_gate_for_an_offline_owner() {
    let (mut scene, _ids) = region(
        CREATE_GROUP_OBJECTS,
        true,
        OWNER,
        GROUP,
        1,
        STRANGER_GETS_NOTHING,
    );
    // The parcel is deeded to the group and carries `CreateGroupObjects`, and
    // the owner is not the parcel's owner and no administrator, so every arm
    // above 1814 stays closed and the answer turns on the group term alone.
    member(&mut scene, OWNER, rezzing(), &[]);
    assert!(
        scene.can_rez_at(OWNER, SEAT),
        "the copy answers while he is here"
    );

    let (reply, _stored) = pending();
    assert!(answer(
        Request::Remove {
            agent: OWNER,
            owner: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    assert!(
        !scene.can_rez_at(OWNER, SEAT),
        "the viewer's copy went with the viewer"
    );
    assert!(
        scene.can_rez_at_with(OWNER, SEAT, &granting()),
        "the service answers for an owner who is not in the region"
    );
    assert!(
        !scene.can_rez_at_with(OWNER, SEAT, &BTreeMap::new()),
        "a failed fetch is the pin's null, not the copy beside it"
    );

    // The same gate for an agent who *is* a viewer: the carried answer replaces
    // the copy rather than backing it up.
    member(&mut scene, AGENT, HashMap::new(), &[]);
    assert!(!scene.can_rez_at(AGENT, SEAT));
    assert!(scene.can_rez_at_with(AGENT, SEAT, &granting()));
    scene.note_group_powers(AGENT, &rezzing());
    assert!(scene.can_rez_at(AGENT, SEAT));
    assert!(!scene.can_rez_at_with(AGENT, SEAT, &BTreeMap::new()));
}

/// A deeded group's `ObjectManipulate` in the group service's copy opens the
/// permission gate, at [`Scene::allows_permission_change`].
///
/// The twelfth gate hand-rolls the pin's `CanEditObjectPerms`
/// (`PermissionsModule.cs` 1362–1388): the region's settings at 1365, then the
/// owner, then a deeded group's `EffectiveOwnerPerms` modify at 1373–1378, and
/// only then the group service's `ObjectManipulate` power at 1381. That last
/// term is the service read at 973 and not the client's cache at 1028, which is
/// why the gate takes the door's `group_powers(group)` accessor and is its only
/// reader. The object has to be deeded for the gate to reach that term at all:
/// an undeeded object is refused two terms earlier, and the case would then
/// witness the refusal and not the powers.
///
/// Red on a `group_powers` that stopped reading the copy, and red on a gate that
/// dropped the `ObjectManipulate` term.
#[test]
fn a_deeded_groups_manipulate_in_the_service_copy_opens_the_permission_gate() {
    let (mut scene, ids) = region(0, false, GROUP, GROUP, 1, STRANGER_GETS_NOTHING);
    member(&mut scene, AGENT, HashMap::new(), &[]);
    scene.permission_mode = PermissionMode::Enforce;
    assert!(
        !scene.allows_permission_change(AGENT, ids[0]),
        "the object is deeded, so the answer turns on the copy alone"
    );

    // A role change pushes the new answer through the stamp both doors call, and
    // the login map is still empty: the gate reads the copy and not the cache.
    let mut manipulated = HashMap::new();
    manipulated.insert(GROUP, crate::client_flags::OBJECT_MANIPULATE);
    scene.note_group_powers(AGENT, &manipulated);
    assert!(
        scene.viewers[&AGENT].link.rights.groups.is_empty(),
        "the login map stays empty, as the arrival's fetch left it"
    );
    assert!(
        scene.allows_permission_change(AGENT, ids[0]),
        "the service's answer opens the gate"
    );

    // The reverse of the same push takes the right back.
    scene.note_group_powers(AGENT, &HashMap::new());
    assert!(!scene.allows_permission_change(AGENT, ids[0]));
}

/// The refusals counted off the diag metrics for the age bound's own id (Q876),
/// read across the lock the case below takes. A delta and not an absolute, so a
/// hit another test leaves on the process-global counter cannot be read as this
/// case's.
fn age_hits() -> u64 {
    crate::parcels::limit_hits(ferroan_diag::REGION_GROUP_POWERS_AGE, "refuse")
}

/// The lines the diag ring holds for the age bound's id, in the order they were
/// written. The ring is the `# recent events` half of `ferroan_diag::render`,
/// and a line in it is a line the minute's bucket let through.
///
/// What the ring holds is not a count of what happened: one line per id gets
/// through per `RATE_INTERVAL` of sixty seconds and the rest are suppressed, so
/// this can be one line for seven reports or two for the same number. Read it
/// for the shape of a readout and not for how many there were --
/// [`assert_age_readout_shape`] -- and take the count from [`age_hits`].
fn age_readouts() -> Vec<String> {
    let prefix = format!("limit {} ", ferroan_diag::REGION_GROUP_POWERS_AGE);
    let mut lines = Vec::new();
    let mut events = false;
    for line in ferroan_diag::render().lines() {
        if line == "# recent events" {
            events = true;
        } else if events && line.starts_with(&prefix) {
            lines.push(line.to_owned());
        }
    }
    lines
}

/// One `key=value` field of a diag event line, read whole rather than matched
/// as a substring, so `observed=61` is not satisfied by `observed=610`.
fn readout_field(line: &str, key: &str) -> String {
    line.split_whitespace()
        .filter_map(|word| word.strip_prefix(&format!("{key}=")))
        .next()
        .unwrap_or_else(|| panic!("{line}: no {key} field"))
        .to_owned()
}

/// The `route=` field of a diag event line, read between its two delimiters
/// rather than matched as a substring and rather than split on whitespace.
///
/// [`readout_field`] gives the first reason: `route=group powers age` is
/// satisfied by `route=group powers ageing`, and the battery's R15 is exactly
/// that rename. The second reason is why this helper exists at all where
/// [`readout_field`] does not: the route is the one field whose value carries
/// spaces, so `split_whitespace` hands back `route=group` and the rest of the
/// value reads as separate words. `ferroan_diag`'s own line format
/// (`crates/ferroan-diag/src/lib.rs` 230) writes `route={route} server={server}`,
/// so ` server=` is the terminator; a line without one is a format change and not
/// a line to guess at, and it panics rather than answering.
fn readout_route(line: &str) -> &str {
    let rest = line
        .split_once("route=")
        .unwrap_or_else(|| panic!("{line}: no route field"))
        .1;
    rest.split_once(" server=")
        .unwrap_or_else(|| panic!("{line}: no ` server=` terminator after the route"))
        .0
}

/// The shape every line the ring holds for the age bound's id must carry (Q876):
/// the bound's soft refusal, the bound itself as `configured`, an age at or past
/// the one that crossed it as `observed`, and the route that raised it, read
/// whole by [`readout_field`] and [`readout_route`] and not matched as a
/// substring -- R15 is a rename to a strict extension of the route this one
/// expects, and a `contains` is satisfied by an extension.
///
/// The ring is the only witness of those four. `ferroan_diag`'s counter carries
/// the id and the action and not the kind, the two figures or the route, so the
/// battery's R14 -- the two figures swapped -- and R15 -- the route renamed --
/// reach nothing else, and both are mutations of the one `refuse` call at
/// `scene_permission_facts.rs` 470–476.
///
/// Every line is checked and no line is counted, because the ring is not this
/// case's to count. Seven cases in this file raise this id -- the age case below
/// and the six [`stale_rezzing_viewer`] users -- and the minute's bucket lets
/// one line per id through per `RATE_INTERVAL` while the counter takes every
/// report, so a line the ring holds may have been written by another of them and
/// this case's own may well have been suppressed. All seven age the copy by the
/// same `GROUP_POWERS_MAX_AGE + 1 s` and all seven reach the same call site, so
/// the shape every line carries is the shape this case's own would, and a second
/// case's line cannot turn the reading red however it lands.
///
/// Non-emptiness is the one assertion here that is not a shape, and it is the
/// one that says the bound raised a readout at all. It holds rather than merely
/// usually holds: a line reaches the ring only when the bucket lets it through,
/// so an empty ring would mean no case had ever crossed this bound, and a line
/// written inside the last minute cannot have been pushed out of a `RING_CAP` of
/// 1000 by the same gate's at most one line per id per minute.
fn assert_age_readout_shape(lines: &[String], max_age: Duration, min_observed: u64) {
    assert!(
        !lines.is_empty(),
        "the ring holds no line for {} at all, so the bound raised no readout",
        ferroan_diag::REGION_GROUP_POWERS_AGE
    );
    for line in lines {
        assert!(
            line.starts_with(&format!(
                "limit {} soft refuse ",
                ferroan_diag::REGION_GROUP_POWERS_AGE
            )),
            "the readout is not the bound's soft refusal: {line}"
        );
        assert_eq!(
            readout_field(line, "configured"),
            max_age.as_secs().to_string(),
            "the readout does not carry the bound it measured against: {line}"
        );
        let observed: u64 = readout_field(line, "observed")
            .parse()
            .expect("the observed figure is a number");
        assert!(
            observed >= min_observed,
            "the readout does not carry the age that crossed the bound: {line}"
        );
        assert_eq!(
            readout_route(line),
            "group powers age",
            "the readout does not name the route that raised it: {line}"
        );
    }
}

/// A copy past its bound still answers and reports once, at the bound
/// [D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md) picks
/// and `scene_permission_facts.rs` holds.
///
/// Sixty seconds is the pin's own groups-addon cache life
/// (`RemoteConnectorCacheWrapper.cs` 49, written at 83), so a Ferroan copy of the
/// same age answers what the pin's connector would have been answering. The
/// alternative — dropping a stale copy — would refuse every group right sixty
/// seconds after each login, because nothing else refreshes the copy in
/// production until Q770's notifier lands. Red on the old code, which had no
/// bound to honour and no readout to raise.
///
/// The readout is read off the diagnostics and not off the entry's own latch.
/// The latch is set by the `swap` that runs *before* the report, so a case that
/// reads only the latch stays green with the `refuse` call deleted, and a second
/// read of it cannot show the line went out once rather than never. What is
/// asserted here is the counter's delta -- the once-per-entry, and the one
/// witness that is this case's alone -- and the shape of the readout the ring
/// holds for the bound, which is the only witness of its kind: of the two
/// figures and the route, nothing else carries them. The ring's own line count
/// is not asserted and cannot be; [`assert_age_readout_shape`] gives the reason.
#[test]
fn a_copy_past_its_age_still_answers_and_reports_once() {
    // The lock, for the reason the gone-script-thread case in
    // `targets_replay.rs` gives: the counter is process-global, cargo runs one
    // binary's tests in parallel, and seven cases in this file reach this id --
    // this one and the six [`stale_rezzing_viewer`] users. All seven take the
    // same lock, which is what makes the deltas below this case's and not a mix
    // of the seven's.
    let _limits = crate::parcels::limits_lock();
    let (mut scene, _ids) = region(
        CREATE_GROUP_OBJECTS,
        true,
        OWNER,
        GROUP,
        1,
        STRANGER_GETS_NOTHING,
    );
    let rights = DeleteRights {
        groups: rezzing(),
        ..Default::default()
    };
    viewer(&mut scene, AGENT, rights);

    let max_age = super::super::scene_permission_facts::GROUP_POWERS_MAX_AGE;
    let before = age_hits();
    assert!(scene.can_rez_at(AGENT, SEAT));
    assert_eq!(
        age_hits(),
        before,
        "a fresh copy raised the bound's readout"
    );

    let aged = max_age + Duration::from_secs(1);
    assert!(
        scene.age_group_powers(AGENT, aged),
        "the viewer has no group-service copy to age"
    );
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "a stale copy still answers rather than refusing every group right"
    );
    assert_eq!(
        age_hits(),
        before + 1,
        "the first stale read did not raise the bound's readout exactly once"
    );

    assert_age_readout_shape(&age_readouts(), max_age, aged.as_secs());

    assert!(scene.can_rez_at(AGENT, SEAT));
    assert_eq!(
        age_hits(),
        before + 1,
        "the readout goes out once per entry and not per check"
    );
    // Read again after the extra check and not counted. The rate limiter would
    // suppress a second line inside its minute whatever the code did, so a count
    // of one is equally true of a report that happened and of one that did not:
    // the counter above is the once-per-entry and this second reading only says
    // no line the extra check left behind differs in shape from the first.
    assert_age_readout_shape(&age_readouts(), max_age, aged.as_secs());
}

/// The revalidations the frame's queue holds, drained in the order they were
/// posted (Q876).
///
/// No region worker runs in these scenes, so a job the frame posted stays where
/// it landed and draining is how a case reads what the frame asked for — and a
/// drained job is how a case *replays* one, which is what the two cases that
/// deliver an answer out of band need: the job carries the generation of the copy
/// it was asked for, and an answer for a copy a push has replaced must be dropped.
/// The queue is the hand-built scene's own `_group_powers_hold` — the receiver a
/// production `TerrainFrame` holds and hands to its worker once
/// (`frame/scene_open.rs`'s `group_powers_inbox`) — kept here so a `try_send`
/// meets an open channel and not a closed one.
fn queued_jobs(scene: &mut Scene) -> Vec<GroupPowersJob> {
    let rx = scene
        ._group_powers_hold
        .as_mut()
        .expect("the hand-built scene holds the group-powers queue");
    let mut jobs = Vec::new();
    while let Ok(job) = rx.try_recv() {
        jobs.push(job);
    }
    jobs
}

/// The agents the queue holds jobs for, in the order they were posted (Q876).
///
/// What most cases assert, and the reason this helper exists beside
/// [`queued_jobs`]: the job's other half is the generation of the copy it was
/// asked for, which only a case replaying an answer out of band reads.
fn queued_agents(scene: &mut Scene) -> Vec<Uuid> {
    queued_jobs(scene)
        .into_iter()
        .map(|job| job.agent)
        .collect()
}

/// The refusals counted for the revalidation queue's own id (Q876), read across
/// the lock every case that reads one takes, as [`age_hits`] is for the age
/// bound's.
///
/// The counter and not the ring is this bound's witness. `ferroan_diag` lets one
/// line per id through per `RATE_INTERVAL` of sixty seconds (`lib.rs` 27, the
/// `last_log` gate at 515–525) while its counter takes every report, and more
/// than one case below raises this id, so a second case inside the first's
/// minute would find its line suppressed and a ring assertion red with no defect
/// in the code under test. The counter cannot go vacuous that way.
fn job_hits() -> u64 {
    crate::parcels::limit_hits(ferroan_diag::REGION_GROUP_POWERS_JOBS, "refuse")
}

/// A scene with one viewer attached over a group-deeded parcel whose copy is
/// past [`GROUP_POWERS_MAX_AGE`], ready for a revalidation case (Q876).
///
/// The viewer holds [`rezzing`], so the gate admits while the copy stands and a
/// case turns on what a door does to the copy and not on the masks. The aging is
/// [`Scene::age_group_powers`]'s and the same `+ 1 s` the age case above uses, so
/// every case here raises the age bound's counter the same amount and the
/// readout they leave behind carries the same figures.
fn stale_rezzing_viewer() -> Scene {
    let (mut scene, _ids) = region(
        CREATE_GROUP_OBJECTS,
        true,
        OWNER,
        GROUP,
        1,
        STRANGER_GETS_NOTHING,
    );
    member(&mut scene, AGENT, rezzing(), &[]);
    let aged = super::super::scene_permission_facts::GROUP_POWERS_MAX_AGE + Duration::from_secs(1);
    assert!(
        scene.age_group_powers(AGENT, aged),
        "the viewer has no group-service copy to age"
    );
    scene
}

/// A read past the age posts one revalidation and not one per read
/// (Q876).
///
/// The pin never has to choose between the two, because its read *is* the fetch:
/// an entry past its lifetime is removed (`ExpiringCacheOS.cs` 130) and the read
/// that finds it gone fetches again on the spot (`RemoteConnectorCacheWrapper.cs`
/// 350, `GetAgentGroupMemberships`'s `firstCall` branch). Ferroan's frame thread
/// does no I/O (D39) and its check may not block, so the frame posts the agent
/// and serves the copy while the answer is out — and `m_ActiveRequests` (52, held
/// at 385–387, released in the `finally` at 400–405) is what keeps that to one
/// fetch per
/// agent per cache life rather than one per check.
///
/// Red on the code before the finding, which had no queue, no mark and no
/// refresh at all: the copy the login fetch filled answered every object check
/// until the viewer relogged, however far the service had moved.
#[test]
fn a_stale_copy_asks_the_region_once_per_cache_life() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();

    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "a stale copy still answers rather than refusing every group right"
    );
    assert_eq!(
        queued_agents(&mut scene),
        vec![AGENT],
        "the first read past the bound did not ask the region exactly once"
    );

    for _ in 0..3 {
        assert!(scene.can_rez_at(AGENT, SEAT));
    }
    assert!(
        queued_agents(&mut scene).is_empty(),
        "every read until an answer landed asked again, which is one job per \
         check and not the pin's one per cache life"
    );
}

/// The answer door replaces the copy whole, re-stamps it and releases the mark
/// (Q876).
///
/// `SceneAnswer`'s group read posts through
/// [`TerrainFrame::group_powers_updated`], which is the pin's `Put` over
/// `memberships-<AgentID>` (`RemoteConnectorCacheWrapper.cs` 397): the entry is
/// overwritten, so the next cache life runs from the answer and not from the push
/// that filled the copy before it, and `m_ActiveRequests`'s key is released
/// because the fetch answered. Both halves are witnessed here through the queue
/// rather than through the entry's own fields, which are private: the copy the
/// check reads afterwards is the service's new answer, a read of it posts nothing
/// because the age went back to zero, and the next read past that age posts
/// again because the mark went back to clear.
///
/// This is the push door and not the revalidation's: nothing in the frame asked
/// for the (386)'s read, so it lands whatever generation the copy carries and
/// issues a fresh one, which is what supersedes a revalidation in flight
/// (`a_late_refresh_does_not_undo_a_newer_revocation` is the other half). The
/// premise below therefore witnesses that the push lands *while* one is out, not
/// that one had to be.
#[test]
fn the_answer_door_replaces_the_copy_and_releases_the_mark() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    assert!(scene.can_rez_at(AGENT, SEAT));
    // The premise rather than this case's subject -- the ask is witnessed in
    // full by `a_stale_copy_asks_the_region_once_per_cache_life` -- and asserted
    // here because a push has to land while a revalidation is out, which is the
    // state the finding below is about. It carries a message for that reason: a
    // frame that stopped asking would leave nothing in flight to supersede, and
    // the bare comparison fails with `left: []` and no word about it.
    assert_eq!(
        queued_agents(&mut scene),
        vec![AGENT],
        "no revalidation is in flight, so this push supersedes nothing"
    );

    // An empty answer, which is the pin's null: `GroupMemberPowers` answers false
    // when `GroupsModule` is null (549–550) and the parcel's group then holds no
    // rez right however the masks read.
    // No reply channel: the request carries no answer, because the producer of
    // the post does not wait on its delivery (`frame.rs`'s
    // `GroupPowersUpdated` arm).
    assert!(answer(
        Request::GroupPowersUpdated {
            agent: AGENT,
            powers: BTreeMap::new(),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the check kept reading the copy the service's answer had replaced"
    );
    assert!(
        queued_agents(&mut scene).is_empty(),
        "the replaced copy is fresh again, so the read after it asked a second \
         time inside the same cache life"
    );

    let aged = super::super::scene_permission_facts::GROUP_POWERS_MAX_AGE + Duration::from_secs(1);
    assert!(scene.age_group_powers(AGENT, aged));
    assert!(!scene.can_rez_at(AGENT, SEAT));
    assert_eq!(
        queued_agents(&mut scene),
        vec![AGENT],
        "the answer did not release the mark, so no later read asks again"
    );
}

/// A refresh that failed stops the expired copy answering and releases the mark
/// (Q876).
///
/// The pin never serves an entry it has purged. `ExpiringCacheOS` removes one
/// past its expiry on the cache's own interval (115–144, the removal at
/// 129–130), and the read that then finds the key gone adds it to
/// `m_ActiveRequests` and runs the fetch (`RemoteConnectorCacheWrapper.cs`
/// 378–396): when the delegate throws, the `finally` at 400–405 releases the key
/// and nothing is `Put`, so the exception leaves `GetAgentGroupMemberships` and
/// its caller gets no membership at all — `GroupsModule.GetMembershipData`
/// (933–940) answers null and `IsGroupMember` (537–542) refuses. An outage
/// therefore costs the group rights the service has not renewed since the
/// outage began, and not the grant it handed out before.
///
/// Ferroan's frame cannot fetch (D39), so the copy stands in for the entry and
/// the two halves are the same two: the failure releases the mark, so the next
/// read asks again rather than waiting out a cache life, and it marks the entry,
/// so a read that finds it past the age answers nothing while the service is
/// down. A copy a push has replaced since the ask is left alone, because a
/// failure that lands after a fresh push belongs to the push before it and not to
/// the copy now standing; the generation the job carries is what says so, and it
/// covers the case the age could not — a viewer who left and came back inside the
/// flight, whose new copy is fresh whatever the clock says.
///
/// Red on the code beneath this commit, which cleared only the mark and went on
/// serving the expired grant: the assertion after the failure read
/// `can_rez_at` true, so group-only rez stayed permitted for the whole outage.
#[test]
fn a_failed_refresh_stops_the_expired_copy_answering() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    assert!(scene.can_rez_at(AGENT, SEAT));
    // The premise, as above: the door below answers a fetch that failed, and a
    // frame that stopped asking would leave no fetch to fail. The queue is kept
    // in a variable rather than compared, because the answer below carries the
    // job's generation back and that is the number the copy is tested against.
    let jobs = queued_jobs(&mut scene);
    assert_eq!(
        jobs.iter().map(|job| job.agent).collect::<Vec<_>>(),
        vec![AGENT],
        "no revalidation is in flight, so this door has no failure to land"
    );
    let generation = jobs[0].generation;

    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation,
            powers: None,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the failed refresh left the expired copy answering, so a grant the \
         service has not renewed since before the outage started is still \
         authorising group-only rez"
    );
    assert_eq!(
        queued_agents(&mut scene),
        vec![AGENT],
        "the failure did not release the mark, so the copy's next stale read \
         waits out a cache life instead of asking again"
    );

    // The retry stays bounded by the mark rather than stopping with the answer,
    // and an answer that lands clears the mark the failure set: the pin's `Put`
    // over the entry the failed fetch left untouched (397). The generation is the
    // same one, because a failure does not stamp the copy — only a write does.
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation,
            powers: Some(rezzing().into_iter().collect()),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "a refresh that answered did not clear the failure the copy was \
         carrying, so the outage outlasts it"
    );
    assert!(
        queued_agents(&mut scene).is_empty(),
        "the replaced copy is fresh again, so nothing is out"
    );
}

/// A failure for a copy a push has replaced marks nothing (Q876, the fourth
/// review round's first finding).
///
/// `Scene::note_group_powers_failed` carries a generation test and nothing else:
/// no viewer guard, because an entry exists only for an agent with an open
/// viewer and the departure has already dropped it, and no age test, because the
/// age was a proxy for the fact the generation states exactly. Two of the three
/// combinations are witnessed beside this one — a failure landing on the copy it
/// was asked for refuses the group rights in it, above, and an *answer* for a
/// copy a push replaced is dropped in `a_late_refresh_does_not_undo_a_newer_revocation`
/// below — and the third is the one this case is for, because nothing else
/// reaches it: the push is the newer answer, the service did answer for the grant
/// it carried, and marking the copy it wrote would refuse rights nobody took
/// back.
///
/// The mark is not observable on a fresh copy, because `group_powers_copy` reads
/// `failed` only inside its past-the-age arm and that is the arm a read asks
/// from. So the case ages the replacement before it reads, and that aging is what
/// turns a deleted generation test from a silent no-op into a refusal: without
/// it this case would pass on the code beneath it and witness nothing.
///
/// The last half is the other direction and keeps the case from passing on a
/// frame that dropped every failure — the same `None`, carrying the generation
/// the copy now standing was asked for, refuses.
#[test]
fn a_failure_for_a_copy_a_push_replaced_marks_nothing() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    assert!(scene.can_rez_at(AGENT, SEAT));
    // The revalidation in flight, and the generation of the copy it asked for.
    let jobs = queued_jobs(&mut scene);
    assert_eq!(
        jobs.iter().map(|job| job.agent).collect::<Vec<_>>(),
        vec![AGENT],
        "no revalidation is in flight, so there is no failure to land out of date"
    );
    let superseded = jobs[0].generation;

    // The push that replaces the copy inside the flight: the (386) read's own
    // answer, which nothing in the frame asked for and which grants.
    assert!(answer(
        Request::GroupPowersUpdated {
            agent: AGENT,
            powers: granting(),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "the push did not replace the copy with the grant it carried, so this \
         case has nothing for a stale failure to spare"
    );

    // The worker's older failure, delivered after the push. Its generation is the
    // number of the copy the push replaced.
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation: superseded,
            powers: None,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));

    // The replacement past its age, so the mark this case is about is the one a
    // read consults.
    let aged = super::super::scene_permission_facts::GROUP_POWERS_MAX_AGE + Duration::from_secs(1);
    assert!(scene.age_group_powers(AGENT, aged));
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "a failure for the copy the push replaced marked the copy the push \
         wrote, so a grant the service answered for is refused"
    );
    let jobs = queued_jobs(&mut scene);
    assert_eq!(jobs.len(), 1, "the aged copy did not ask the region again");
    assert!(
        jobs[0].generation > superseded,
        "the copy the push wrote did not issue a generation above the one the \
         superseded job carried, so the failure could not be told apart"
    );

    // The other direction: the same failure, carrying the generation the copy
    // now standing was asked for, refuses.
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation: jobs[0].generation,
            powers: None,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the failure for the copy now standing did not refuse it, so this case \
         would pass on a frame that dropped every failure"
    );
}

/// A late refresh must not undo a newer revocation (Q876, the third review
/// round's second finding).
///
/// Red on the code beneath this commit, and red for the reason the finding names:
/// the frame has no way to tell the two deliveries apart, because both name the
/// agent and nothing else. The revalidation the stale read posted is in flight, a
/// newer revocation lands while it is out and refuses group-only rez, and then the
/// worker's older grant lands and permits it again — having also restarted the
/// sixty-second lifetime, so the revocation is refused for another cache life at
/// most. The pin cannot reach this state, because it serialises per cache key
/// through `m_ActiveRequests`: a reader that finds the key held starts no second
/// fetch and sleeps 50 ms and loops (`RemoteConnectorCacheWrapper.cs` 52, held at
/// 385–387, 407–408), so only one answer can ever be in flight for one agent and
/// a `Put` at 397 cannot land between the ask and its own answer. Ferroan's frame
/// does no I/O (D39) and its two producers post independently, so the tie the pin
/// gets from the set has to be carried instead.
///
/// The tie is the generation: every write issues a fresh one, a job carries the
/// copy's, and an answer lands only while the copy still carries the number the
/// job named. The counter is scene-wide and never reset, which is the relog half
/// — a departure drops the copy and the re-attach stamps one above every
/// generation already issued, so a fetch in flight across it cannot land on the
/// copy the viewer comes back with. The case's last half witnesses the other
/// direction, that an answer for the copy now standing does land, because a frame
/// that dropped every answer would pass the three assertions above it too.
#[test]
fn a_late_refresh_does_not_undo_a_newer_revocation() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    assert!(scene.can_rez_at(AGENT, SEAT));
    // The revalidation in flight, and the generation it names: the worker's
    // answer carries that number back, and this case replays it after a push has
    // replaced the copy.
    let jobs = queued_jobs(&mut scene);
    assert_eq!(
        jobs.iter().map(|job| job.agent).collect::<Vec<_>>(),
        vec![AGENT],
        "no revalidation is in flight, so there is no late answer to land"
    );
    let superseded = jobs[0].generation;

    // The newer revocation: the (386) data update's own read, which nothing in
    // the frame asked for and which therefore lands whatever generation the copy
    // carries.
    assert!(answer(
        Request::GroupPowersUpdated {
            agent: AGENT,
            powers: BTreeMap::new(),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the newer revocation did not refuse group-only rez"
    );

    // The worker's older answer, fetched before the revocation and delivered
    // after it. Its generation is the number of the copy the revocation replaced.
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation: superseded,
            powers: Some(rezzing().into_iter().collect()),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "a late refresh undid a newer revocation, so a grant the service has \
         since withdrawn authorises group-only rez again and restarts its \
         sixty-second lifetime"
    );

    // The other direction: a revalidation asked for by the copy now standing
    // carries its generation and lands.
    let aged = super::super::scene_permission_facts::GROUP_POWERS_MAX_AGE + Duration::from_secs(1);
    assert!(scene.age_group_powers(AGENT, aged));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the revoked copy holds no membership, so the read that asks must still \
         answer nothing from it"
    );
    let jobs = queued_jobs(&mut scene);
    assert_eq!(jobs.len(), 1, "the aged copy did not ask the region again");
    assert!(
        jobs[0].generation > superseded,
        "the copy the revocation wrote did not issue a generation above the one \
         the superseded job carried, so the tie would not survive a relog"
    );
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation: jobs[0].generation,
            powers: Some(rezzing().into_iter().collect()),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "the revalidation the copy now standing asked for did not land, so the \
         tie refuses every answer and not only the superseded one"
    );
}

/// An answer that lands after the viewer left is dropped, not stored (Q876).
///
/// A revalidation is in flight across a departure more often than any other
/// push: the fetch is a round trip to the group service and the viewer can leave
/// inside it. The two doors drop it for different reasons and this case is the
/// revalidation's: a departure removes the copy, so there is nothing for the
/// generation the job carries to match and [`Scene::note_group_powers_revalidated`]
/// writes nothing. The push's is [`Scene::note_group_powers`]'s viewer guard, the
/// same one the rights push carries, and
/// `the_group_powers_copy_dies_with_its_viewer` witnesses that half.
///
/// The generation is what carries the tie across the relog as well: the counter
/// is scene-wide and never reset, so the copy a re-attach stamps is above every
/// generation already issued and a fetch in flight when the viewer left cannot
/// land on it.
#[test]
fn an_answer_that_lands_after_the_departure_is_dropped() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    assert!(scene.can_rez_at(AGENT, SEAT));
    // The premise, as above: the case drops a viewer while its revalidation is
    // in flight, so the flight is what has to exist before it can be dropped, and
    // the job is kept because the answer below carries its generation back.
    let jobs = queued_jobs(&mut scene);
    assert_eq!(
        jobs.iter().map(|job| job.agent).collect::<Vec<_>>(),
        vec![AGENT],
        "no revalidation is in flight, so the departure has nothing to drop"
    );
    let generation = jobs[0].generation;

    let (reply, _stored) = pending();
    assert!(answer(
        Request::Remove {
            agent: AGENT,
            owner: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(!scene.group_powers.contains_key(&AGENT));

    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation,
            powers: Some(rezzing().into_iter().collect()),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.group_powers.contains_key(&AGENT),
        "a revalidation that landed after the departure was stored for an agent \
         who is gone"
    );
    assert!(!scene.can_rez_at(AGENT, SEAT));
}

/// A fetch in flight across a relog cannot land on the copy the viewer comes back
/// with (Q876, the fourth review round's second finding).
///
/// Three doc comments claim the relog half of the tie — that the generation
/// counter is scene-wide and never reset, so the copy a re-attach stamps is above
/// every generation already issued and a fetch in flight when the viewer left
/// cannot land on it — and nothing witnessed it. The case above replays its
/// answer after the departure and never brings the viewer back, which needs only
/// that the copy be gone; the late-refresh case compares two generations inside
/// one attachment. A per-attach counter, or one reset on departure, would have
/// passed both, because neither needs the counter to outlive the viewer.
///
/// The returned viewer's login map holds nothing, so the copy the re-attach stamps
/// answers no group right and the gate refuses on its own; the stale answer
/// carries a grant, and landing it would admit. That is the witness — the
/// generation the flight names is below the one the re-attach issued — and the
/// last half is the other direction, so the tie cannot pass by refusing
/// everything.
#[test]
fn a_fetch_in_flight_across_a_relog_cannot_land_on_the_returned_viewer() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    assert!(scene.can_rez_at(AGENT, SEAT));
    let jobs = queued_jobs(&mut scene);
    assert_eq!(
        jobs.iter().map(|job| job.agent).collect::<Vec<_>>(),
        vec![AGENT],
        "no revalidation is in flight, so the relog has nothing to carry across it"
    );
    let across = jobs[0].generation;

    // The viewer leaves inside the flight.
    let (reply, _stored) = pending();
    assert!(answer(
        Request::Remove {
            agent: AGENT,
            owner: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(!scene.group_powers.contains_key(&AGENT));

    // The viewer comes back, and this time the login map holds nothing.
    member(&mut scene, AGENT, HashMap::new(), &[]);
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "the returned viewer admitted from its own copy, so the case has no \
         refusal for the stale answer to undo"
    );

    // The generation the returned copy asks for is above every one already
    // issued. The counter is scene-wide and a departure does not reset it, which
    // is the whole of the tie.
    let aged = super::super::scene_permission_facts::GROUP_POWERS_MAX_AGE + Duration::from_secs(1);
    assert!(scene.age_group_powers(AGENT, aged));
    assert!(!scene.can_rez_at(AGENT, SEAT));
    let jobs = queued_jobs(&mut scene);
    assert_eq!(jobs.len(), 1, "the returned viewer's copy did not ask");
    assert!(
        jobs[0].generation > across,
        "the re-attach did not stamp a generation above the one the flight \
         carries, so a counter reset on departure would pass this case"
    );

    // The fetch that was in flight when the viewer left lands now, carrying the
    // generation of the copy that is gone.
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation: across,
            powers: Some(rezzing().into_iter().collect()),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        !scene.can_rez_at(AGENT, SEAT),
        "a fetch in flight across the relog landed on the copy the viewer came \
         back with, so a grant authorises group-only rez again after the viewer \
         left and came back"
    );

    // The other direction: the answer the returned copy asked for lands.
    assert!(answer(
        Request::GroupPowersRevalidated {
            agent: AGENT,
            generation: jobs[0].generation,
            powers: Some(rezzing().into_iter().collect()),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "the tie refuses every answer and not only the one across the relog"
    );
}

/// A full queue raises its own bound, drops the job and asks again when room
/// frees (Q876).
///
/// `region.group-powers-jobs` is hard and its own file, because the queue is
/// Ferroan's and the pin has no counterpart: its reader is the fetcher, so it has
/// no "queue full" and no "no worker". Sixteen viewers all stale at once is what
/// fills it — every one of them reads every frame — and the job the sixteenth
/// read's ask finds no room for is dropped with the mark cleared, which is the
/// pin's own shape for a read that could not fetch: its reader retries on the
/// next call. So the copy keeps answering throughout and the next read after a
/// slot frees posts the agent it was for.
///
/// The count is the witness that the refused job was not queued anyway: sixteen,
/// not seventeen.
#[test]
fn a_full_queue_reports_the_bound_and_asks_again_when_room_frees() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();

    for _ in 0..GROUP_POWERS_JOBS {
        assert!(
            scene
                .group_powers_tx
                .try_send(GroupPowersJob {
                    agent: OTHER_AGENT,
                    // A filler is never answered, and `0` is the generation no
                    // copy carries, so even if one were its answer could not
                    // land on a copy this scene wrote.
                    generation: 0,
                })
                .is_ok(),
            "the queue took fewer than its bound"
        );
    }

    let before = job_hits();
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "a full queue refused the check instead of dropping the revalidation"
    );
    assert_eq!(
        job_hits(),
        before + 1,
        "the full queue did not raise its bound exactly once"
    );

    // One slot frees when the worker takes a job, which is what the drain loop
    // does and what `queued_jobs` stands in for.
    {
        let rx = scene
            ._group_powers_hold
            .as_mut()
            .expect("the hand-built scene holds the queue");
        assert!(
            matches!(rx.try_recv(), Ok(job) if job.agent == OTHER_AGENT),
            "the queue does not hold the fillers it was given"
        );
    }

    assert!(scene.can_rez_at(AGENT, SEAT));
    assert_eq!(
        job_hits(),
        before + 1,
        "a freed slot made the read ask again, which raised the bound twice"
    );
    let queued = queued_agents(&mut scene);
    assert_eq!(
        queued.len(),
        GROUP_POWERS_JOBS,
        "the queue holds the fillers and the new job, so the refused one was \
         queued anyway"
    );
    assert_eq!(
        queued.last(),
        Some(&AGENT),
        "the read that found room did not post the agent it was for"
    );
}

/// A closed queue is the absence of a worker and not an overrun of the queue
/// (Q876).
///
/// Two ways to reach it: a region with no groups connector takes the inbox and
/// drops it (`ferroan-region`'s `startup.rs`), because a revalidation there could
/// only re-store the empty map the arrival already put in the copy; and a region
/// whose worker died leaves the receiver gone with it. Neither is a bound the pin
/// has — its reader is the fetcher — so neither reports, and the copy keeps
/// answering its own age exactly as it does with a worker.
///
/// The mark staying set on a closed channel is argued and not witnessed: it is a
/// cost saving, because a `try_send` on a channel that can never take the job
/// costs a frame's time on every stale read, and clearing it would report nothing
/// either way.
#[test]
fn a_closed_queue_is_not_a_bound() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = stale_rezzing_viewer();
    scene._group_powers_hold = None;

    let before = job_hits();
    assert!(
        scene.can_rez_at(AGENT, SEAT),
        "a stale copy stopped answering while no worker could be asked"
    );
    assert!(scene.can_rez_at(AGENT, SEAT));
    assert_eq!(
        job_hits(),
        before,
        "a closed queue raised the bound, which is a worker's absence and not a \
         queue overrun"
    );
}

/// The friends' grant on the addressed part answers the by-id delete, at
/// [`Scene::allows_by_id`] with [`ObjectAction::DeleteById`].
///
/// The pin's `CanDeleteObjectByIDs` asks `IsFriendWithPerms(objectID, owner)`
/// (1314) with the *addressed part's* UUID as the grantee, while
/// `CanDeleteObject` asks it with the linkset root's (1275) — TB96, which
/// `object_permissions.rs` 430 encodes. `friend-with-modify-rights` records
/// both halves: the grant on the acting agent answers `canEdit` and `canDelete`
/// is false, and `object-grant-child` records the part grant answering
/// `canDeleteById` while `canDelete` stays false.
///
/// Red on the old code, whose nine handlers passed `no_friend_grant`, a helper
/// answering `false`, and whose two hand-rolled closures compared the owner
/// against the root's own owner and the grantee against the root's own UUID —
/// always the arguments the engine passes, so neither comparison decided
/// anything.
#[test]
fn the_friends_grant_on_the_addressed_part_answers_the_by_id_delete() {
    let (mut scene, ids) = region(0, false, OWNER, GROUP, 2, STRANGER_GETS_NOTHING);
    member(&mut scene, AGENT, HashMap::new(), &[CHILD_UUID]);

    assert!(
        scene.allows_by_id(AGENT, ids[1], ObjectAction::DeleteById),
        "the grant names the addressed part, and 1314 asks about it"
    );
    assert!(
        !scene.can_delete(AGENT, ids[1]),
        "the presence overload asks about the root's UUID, which the grant does not name"
    );
    assert!(
        !scene.allows_edit(AGENT, ids[1]),
        "and no edit mask admits the stranger"
    );
}

/// A worn object refuses a stranger before the group and everyone rights are
/// looked at, at [`Scene::allows_edit`].
///
/// `with_target` always built its `ActionTarget` with `attachment: false`, so
/// the pin's refusal at 1014–1015 (the presence overload; 961–962 is the UUID
/// one) never ran and the stranger read the group's masks. The scene below
/// gives the group modify, so the old code admitted: red on it.
///
/// The two derez callers already filtered worn objects — `derez_objects` skips
/// one for a delete and `scene_attachments.rs` pre-checks one for a take — so
/// the flag's only effect is on the gates that were wrong, which is why the
/// change is confined. The attach request's own pre-check stays for the reason
/// its comment gives: the pin *announces* that refusal (1974–1975 into the
/// caller's alert) where `ActionPermissions::allows` answers silently.
#[test]
fn a_worn_object_refuses_a_stranger_before_the_group_rights() {
    let (mut scene, ids) = region(0, false, OWNER, GROUP, 1, GROUP_HOLDS_MODIFY);
    let mut groups = HashMap::new();
    groups.insert(GROUP, 0);
    member(&mut scene, AGENT, groups, &[]);
    scene.objects.set_attachment(ids[0], 1);

    assert!(
        !scene.allows_edit(AGENT, ids[0]),
        "the worn refusal runs ahead of the group masks the login cache holds"
    );
    assert!(
        !scene.allows_move(AGENT, ids[0]),
        "and ahead of the move mask too"
    );
    assert!(
        !scene.can_delete(AGENT, ids[0]),
        "1266 refuses a worn object before the owner"
    );
    assert!(
        !scene.can_take(AGENT, ids[0], false),
        "1974 refuses one before a take"
    );
    assert!(
        !scene.allows_by_id(AGENT, ids[0], ObjectAction::EditById),
        "the UUID overload refuses at 961–962, which the by-id action reads"
    );
}

/// Selection reads the addressed part's group and not the root's (Q876's fifth
/// review finding).
///
/// `CanChangeSelectedState` hands `GenerateClientFlags` the selected part
/// (`Scene.Permissions.cs` 453–457 at Pin10) and `PermissionsModule.cs` 832 asks
/// the client's membership cache for `task.GroupID`, which is per-part data. The
/// door fixed that lookup to `target.root.group_id`, so on a linkset whose child
/// holds another group a member entitled to select the child was refused: the
/// child read the everyone masks, which here carry Transfer alone and so no
/// Move, Modify or OwnerModify bit for `CANSELECTMASK`
/// (`Scene.Permissions.cs` 448–452) to find.
///
/// The masks are the fixture's `group-shared-client-only` words, whose group
/// column holds Modify, and the second and third assertions are the pin's own
/// answers rather than mutations: the root's member is refused the child because
/// 832 asks about the child's group and finds no membership there, and answers
/// for the root because there the part and the group are the same. Red on the
/// old code at the first assertion, which had no part-group slot to read.
#[test]
fn selection_reads_the_addressed_part_group() {
    let mut scene = scene_with(&Arc::new(crate::parcels::ParcelMap::test_cover(ESTATE, 0)));
    scene.permission_mode = PermissionMode::Enforce;
    scene.objects = admitted_with_child_group(OWNER, GROUP, OTHER_GROUP, 2, GROUP_HOLDS_MODIFY);
    let (root_id, child_id) = (200, 201);
    let mut child_groups = HashMap::new();
    child_groups.insert(OTHER_GROUP, 0);
    member(&mut scene, AGENT, child_groups, &[]);
    let mut root_groups = HashMap::new();
    root_groups.insert(GROUP, 0);
    member(&mut scene, OTHER_AGENT, root_groups, &[]);

    assert!(
        scene.may_select(AGENT, child_id),
        "832 asks the cache for the addressed part's group, and the child holds it"
    );
    assert!(
        !scene.may_select(OTHER_AGENT, child_id),
        "the root's membership is no answer for the child's group"
    );
    assert!(
        scene.may_select(OTHER_AGENT, root_id),
        "the root answers for itself, the part and the group being one"
    );
}

/// The client's membership cache answers the duplicate gate and the group
/// service does not, at [`Scene::allows_duplicate`].
///
/// `CanDuplicateObject` (1237–1254) reaches `GetObjectPermissions(sp, sog,
/// false)` at 1245, the presence overload, so the root's group powers come from
/// the **client's** cache at 1028 (`client.IsGroupMember` 569,
/// `client.GetGroupPowers` 572) and not from the service the UUID overload
/// reads at 973. [`Scene::allows_duplicate`] left that slot empty until Q876,
/// so a member of the object's group read the everyone masks where the pin
/// reads the group's, and `can_copy` — Copy, and Transfer when the agent is not
/// the owner — refused a copy the pin allows.
///
/// The parcel carries [`CREATE_OBJECTS`], so the gate's rez half answers for
/// every agent and what the case turns on is the mask alone. Red on the old
/// code at the first assertion, which had no cache to read, and red on a door
/// that wired the slot from the service copy at the second.
#[test]
fn the_client_cache_answers_the_duplicate_gate_and_the_service_does_not() {
    let (mut scene, ids) = region(CREATE_OBJECTS, false, OWNER, GROUP, 1, GROUP_HOLDS_COPY);
    member(&mut scene, AGENT, membership_of(GROUP), &[]);
    assert!(
        scene.allows_duplicate(AGENT, ids[0], seat_parcel(&scene)),
        "a member of the object's group copies from the cache the pin reads"
    );

    // The service copy is emptied and the answer does not move: the presence
    // overload never asks the service, so a door that wired the slot from the
    // copy would refuse here.
    scene.note_group_powers(AGENT, &HashMap::new());
    assert!(
        scene.allows_duplicate(AGENT, ids[0], seat_parcel(&scene)),
        "the cache answers, and the emptied copy beside it changes nothing"
    );

    // A second viewer whose cache names another group and whose service copy
    // does name the object's. It arrived, so the refusal below is the masks'
    // and not the presence guard's.
    member(&mut scene, OTHER_AGENT, membership_of(OTHER_GROUP), &[]);
    scene.note_group_powers(OTHER_AGENT, &membership_of(GROUP));
    assert!(
        scene.presence_state(OTHER_AGENT) != PresenceState::Missing,
        "the second viewer arrived over the same seat"
    );
    assert!(
        !scene.allows_duplicate(OTHER_AGENT, ids[0], seat_parcel(&scene)),
        "the service's answer does not stand in for the cache's"
    );
}

// The recorded matrix below replays the oracle's own cases through the door.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recorded {
    cases: Vec<RecordedCase>,
    revision: String,
}

#[derive(Deserialize)]
struct RecordedCase {
    input: RecordedInput,
    settings: RecordedSettings,
    expected: RecordedExpected,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedInput {
    name: String,
    attachment: bool,
    base_mask: u32,
    owner_mask: u32,
    group_mask: u32,
    everyone_mask: u32,
    flags: u32,
    member: bool,
    /// The agent is a member of a group the object does not name. The oracle
    /// puts that membership in `Uuid::from_u128(6)`, which
    /// `client_flags.rs`'s `membership_group` returns for both slots.
    #[serde(default)]
    member_of_other_group: bool,
    powers: u64,
    friend_can_modify: bool,
    owns_object: bool,
    deeded: bool,
    /// The account level the oracle fetched for the case's agent
    /// (`ScenePresence.cs` 1208–1218), which is what the region's
    /// `rights_god_level` folds into the controller's rights level. Read by
    /// `recorded_controller` alone.
    user_level: i32,
    #[serde(default)]
    actions: RecordedProbe,
    child: Option<RecordedChild>,
}

/// The oracle's `actions` probe, narrowed to the three words the door's
/// services read. `serviceMember` overrides `member` for the group service's
/// slot alone, which is the pair of cases below built for; the two grants name
/// the delete grantees TB96 separates. The probe's other words — the missing
/// and deleted object and presence, the forced denial, the absent handler —
/// drive guards that sit ahead of the facts this file witnesses, and no case
/// in [`RECORDED`] carries one.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RecordedProbe {
    service_member: Option<bool>,
    root_grant: bool,
    part_grant: bool,
}

/// The linked child, and the one word the door reads: `observe` names the part
/// the case addresses, which is what makes `object-grant-child`'s grant land on
/// the child and `object-grant-root`'s miss it. The child's own `ownerMask` is
/// not read here — `LinksetPermissions::from_parts` folds it into the linkset
/// the store rebuilds, and the door reads the folded word.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedChild {
    observe: bool,
}

/// The settings the door reads. The fixture's `settings` block is snake_case
/// where its `input` block is camelCase, and `permissionmodules` is the constant
/// `replay_cases` asserts, so neither is restated here. The two mode keys are
/// here because Q876's third review finding turns on them: they are what
/// [`crate::GodController::new`] folds into the levels a viewer arrives with,
/// and a case that reads the god mark has to say which shape it is in rather
/// than assume one.
#[derive(Deserialize)]
struct RecordedSettings {
    serverside_object_permissions: bool,
    automatic_gods: bool,
    implicit_gods: bool,
    /// Read by `recorded_controller`'s premise only: the rights level is the
    /// account level alone while this is on, and the region's fold
    /// (`staff.rs` `rights_god_level`) subtracts it otherwise.
    allow_grid_gods: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedExpected {
    can_edit: bool,
    can_edit_by_id: bool,
    can_delete: bool,
    can_delete_by_id: bool,
    can_link: bool,
    can_delink: bool,
    can_move: bool,
    can_take: bool,
    /// `ScenePresence.IsGod` (`GodController.cs` 128), recorded beside the
    /// decisions so a case that installs the region's god rule can be tied to
    /// the fact the pin observed rather than to the answer it expects. Read by
    /// `the_presence_god_mark_is_the_viewer_s_own_controller_flag` and
    /// `a_live_god_toggle_reaches_the_presence_gates`.
    is_god: bool,
    /// Q858's three toggle steps, recorded for every case
    /// (`tools/permissions-oracle/README.md`: "Q858 adds `expected.god`, the
    /// viewer's own god-mode toggle, as three steps in the pin's order:
    /// `arrival`, `on` and `off`"). Only the two flags are read here; the
    /// `sent` and `alerts` rows are the packet and the alert, and neither this
    /// file nor the door drives them.
    god: RecordedGod,
}

/// One step of the pin's god toggle: the presence's two flags after it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedGodStep {
    is_god: bool,
    /// The oracle's own spelling of `ScenePresence.IsViewerUIGod`, which
    /// `rename_all` would write as `isViewerUiGod` and the fixture does not
    /// carry.
    #[serde(rename = "isViewerUIGod")]
    is_viewer_ui_god: bool,
}

/// `arrival`, `on` and `off`, in the pin's order.
#[derive(Deserialize)]
struct RecordedGod {
    arrival: RecordedGodStep,
    on: RecordedGodStep,
    off: RecordedGodStep,
}

/// The recorded matrix, parsed for every case that replays it. The revision
/// assertion lives here so no case can replay a fixture recorded at another
/// pin: the file is the oracle's own output at Pin10 and its `revision` row is
/// what says so.
fn recorded() -> Recorded {
    let fixture: Recorded = serde_json::from_str(include_str!(
        "../../../../../fixtures/permissions/objects.json"
    ))
    .unwrap();
    assert_eq!(
        fixture.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the fixture is recorded at the pin these cases cite"
    );
    fixture
}

/// The cases replayed through the door, and why each is here.
///
/// `group-shared-client-only` and `group-shared-service-only` are the pair the
/// oracle built for the two sources: the first is in the client's membership
/// cache and not in the service's, the second the reverse, and the recorded
/// answers split on the action's by-id shape — `canEdit` true and
/// `canEditById` false for the first, the reverse for the second.
/// `group-shared-member` and `group-shared-nonmember` hold both sources agreed
/// and vary only the membership, and `member-of-unrelated-group` holds a
/// membership in a group the object does not name, which the client-cache slot
/// has to filter out.
///
/// `friend-with-modify-rights` records the grant on the acting agent (edit and
/// move answer, delete does not), `object-grant-root` and `object-grant-child`
/// record the two delete grantees (TB96), and `attachment-other` and
/// `attachment-friend` record the worn refusal with and without the grant.
/// `permissions-bypassed` records the mode the region installs.
const RECORDED: &[&str] = &[
    "group-shared-client-only",
    "group-shared-service-only",
    "group-shared-member",
    "group-shared-nonmember",
    "member-of-unrelated-group",
    "friend-with-modify-rights",
    "object-grant-root",
    "object-grant-child",
    "attachment-other",
    "attachment-friend",
    "permissions-bypassed",
];

/// The eight decisions a gate here drives, against the pin's recorded answer
/// for every case in [`RECORDED`].
///
/// The door is driven at the handlers, not at [`ActionPermissions`]: a scene
/// carries the case's object, a viewer carries its two group slots and its
/// friends' set, and the gate reads them through
/// [`Scene::permission_facts`]. `twelve_object_decisions_match_pin8_case_by_case`
/// builds the permissions struct by hand and so witnesses the engine; this
/// witnesses the wiring into it, which is what Q876 changed.
///
/// The fixture records twelve object decisions; this case compares eight of
/// them at every case in [`RECORDED`]. The four left out are decisions the
/// eight do not contain: `canRez`, which the cases above drive through
/// `can_rez_at` without comparing the fixture's answer, and `canTakeCopy`,
/// `canDuplicate` and `canSelectObject`, which need the parcel the caller
/// resolved and the copy semantics beside it, or the part's viewer flags
/// rather than the masks. `canDuplicate` has a case of its own,
/// `the_client_cache_answers_the_duplicate_gate_and_the_service_does_not`: this
/// case builds its scene over a parcel naming no group, so that gate's rez half
/// would answer from the fixture's own flags alone, and the case resolves a
/// parcel carrying `CreateObject` and compares the pin's cited lines rather than
/// the fixture's answer. The count below keeps a fixture that stopped
/// carrying the probe from leaving the test comparing nothing.
#[test]
fn the_recorded_matrix_reaches_the_handlers_through_the_door() {
    let fixture = recorded();
    let mut compared = 0usize;
    for name in RECORDED {
        let case = fixture
            .cases
            .iter()
            .find(|case| &case.input.name == name)
            .unwrap_or_else(|| panic!("the fixture carries {name}"));
        let input = &case.input;
        let probe = &input.actions;
        let child = input.child.as_ref();

        // The object's owner, group and masks, as `replay_cases` builds them:
        // `ownsObject` makes the agent the owner, `deeded` makes the group the
        // owner, and neither holds here but both are read so a case that names
        // one cannot pass by accident.
        let owner = if input.owns_object {
            AGENT
        } else if input.deeded {
            GROUP
        } else {
            OWNER
        };
        // The group the case's agent is a member of, which is the object's own
        // unless `memberOfOtherGroup` names another. Both slots answer for the
        // group asked about and no other, so a membership elsewhere answers
        // nothing and the case falls to the everyone masks.
        let member_of = if input.member_of_other_group {
            Uuid::from_u128(6)
        } else {
            GROUP
        };
        let parts = if child.is_some() { 2 } else { 1 };
        let masks = [
            input.base_mask,
            input.owner_mask,
            input.group_mask,
            input.everyone_mask,
        ];
        let (mut scene, ids) = region(input.flags, false, owner, GROUP, parts, masks);
        scene.permission_mode = if case.settings.serverside_object_permissions {
            PermissionMode::Enforce
        } else {
            PermissionMode::Bypass
        };
        // The two group slots. In production they read one fetch — the region's
        // arrival answer goes into the link's membership map and the attach
        // stamps the copy from it — and the door keeps the two apart because
        // the pin has two overloads. These cases differ them on purpose.
        let mut cached = HashMap::new();
        if input.member {
            cached.insert(member_of, input.powers);
        }
        let mut service = HashMap::new();
        if probe.service_member.unwrap_or(input.member) {
            service.insert(member_of, input.powers);
        }
        let mut friends = Vec::new();
        if input.friend_can_modify {
            friends.push(AGENT);
        }
        if probe.root_grant {
            friends.push(ROOT_UUID);
        }
        if probe.part_grant {
            friends.push(CHILD_UUID);
        }
        member(&mut scene, AGENT, cached, &friends);
        // The service slot is the copy, so a role-change push is what fills it
        // when it differs from the link's own map.
        scene.note_group_powers(AGENT, &service);
        if input.attachment {
            scene.objects.set_attachment(ids[0], 1);
        }

        // The addressed part: the fixture observes the child when the case says
        // so, which is what makes `object-grant-child`'s grant land on it.
        let addressed = if child.is_some_and(|child| child.observe) {
            ids[1]
        } else {
            ids[0]
        };
        let expected = &case.expected;
        let label = &input.name;
        assert_eq!(
            scene.allows_edit(AGENT, addressed),
            expected.can_edit,
            "{label}: canEdit"
        );
        assert_eq!(
            scene.allows_by_id(AGENT, addressed, ObjectAction::EditById),
            expected.can_edit_by_id,
            "{label}: canEditById"
        );
        assert_eq!(
            scene.can_delete(AGENT, addressed),
            expected.can_delete,
            "{label}: canDelete"
        );
        assert_eq!(
            scene.allows_by_id(AGENT, addressed, ObjectAction::DeleteById),
            expected.can_delete_by_id,
            "{label}: canDeleteById"
        );
        assert_eq!(
            scene.allows_by_id(AGENT, addressed, ObjectAction::Link),
            expected.can_link,
            "{label}: canLink"
        );
        assert_eq!(
            scene.allows_by_id(AGENT, addressed, ObjectAction::Delink),
            expected.can_delink,
            "{label}: canDelink"
        );
        assert_eq!(
            scene.allows_move(AGENT, addressed),
            expected.can_move,
            "{label}: canMove"
        );
        assert_eq!(
            scene.can_take(AGENT, addressed, false),
            expected.can_take,
            "{label}: canTake"
        );
        compared += 1;
    }
    assert_eq!(
        compared,
        RECORDED.len(),
        "every recorded case named above was replayed"
    );
}

/// The eight decisions this file's cases drive, in the order the fixture
/// records them, for one agent over one root.
fn decisions(scene: &Scene, root: u32) -> [bool; 8] {
    [
        scene.allows_edit(AGENT, root),
        scene.allows_by_id(AGENT, root, ObjectAction::EditById),
        scene.can_delete(AGENT, root),
        scene.allows_by_id(AGENT, root, ObjectAction::DeleteById),
        scene.allows_by_id(AGENT, root, ObjectAction::Link),
        scene.allows_by_id(AGENT, root, ObjectAction::Delink),
        scene.allows_move(AGENT, root),
        scene.can_take(AGENT, root, false),
    ]
}

/// The fixture's eight decision words in the order [`decisions`] answers them.
fn recorded_decisions(expected: &RecordedExpected) -> [bool; 8] {
    [
        expected.can_edit,
        expected.can_edit_by_id,
        expected.can_delete,
        expected.can_delete_by_id,
        expected.can_link,
        expected.can_delink,
        expected.can_move,
        expected.can_take,
    ]
}

/// The same eight names, for an assertion's message.
const DECISION_NAMES: [&str; 8] = [
    "canEdit",
    "canEditById",
    "canDelete",
    "canDeleteById",
    "canLink",
    "canDelink",
    "canMove",
    "canTake",
];

/// The `GodController` a case's viewer arrives with: the region's fold of the
/// account level and the two mode keys, which is what `ferroan-region`'s
/// `staff.rs` `god_controller` (896–902) hands the attach and the frame carries
/// on the viewer's link from there (`ViewerLink::god`).
///
/// The rights level is the account level alone, because both cases this serves
/// carry `allow_grid_gods` and neither agent is the parcel's owner or an estate
/// manager: `staff.rs` `rights_god_level` (847–873) takes the level at
/// 849–851 and nothing below it raises it for these agents. The fold is the
/// region's to own and `staff.rs` tests it; what this helper owes is the three
/// assertions below, which tie the controller it builds to the flags the pin
/// recorded at arrival — `expected.isGod` and `expected.god.arrival` — so a
/// divergence between the two shows here and not in a gate that reads one of
/// them.
fn recorded_controller(case: &RecordedCase) -> crate::GodController {
    assert!(
        case.settings.allow_grid_gods,
        "{}: the rights level is the account level only while this key is on, and \
         this helper does not fold the two estate levels",
        case.input.name
    );
    let god = crate::GodController::new(
        case.input.user_level,
        case.settings.implicit_gods,
        case.settings.automatic_gods,
    );
    let arrival = &case.expected.god.arrival;
    assert_eq!(
        arrival.is_god, case.expected.is_god,
        "{}: the fixture's two arrival rows are one fact and must agree",
        case.input.name
    );
    assert_eq!(
        god.is_god(),
        arrival.is_god,
        "{}: the controller the region builds at arrival carries the pin's IsGod",
        case.input.name
    );
    assert_eq!(
        god.viewer_ui_god(),
        arrival.is_viewer_ui_god,
        "{}: and the viewer's half of it",
        case.input.name
    );
    god
}

/// The viewer's two live god flags, off the controller the attach built and the
/// toggle moves — `ScenePresence.IsGod` and `IsViewerUIGod`
/// (`GodController.cs` 196–197), read the way `apply_god_mark` reads them at
/// `frame.rs` 22804–22807. An agent with no viewer answers the pair the pin's
/// null presence answers: both false, because 990–991 returns before it reads
/// `sp.IsGod`.
fn god_flags(scene: &Scene, agent: Uuid) -> (bool, bool) {
    scene
        .viewers
        .get(&agent)
        .map(|viewer| (viewer.link.god.is_god(), viewer.link.god.viewer_ui_god()))
        .unwrap_or((false, false))
}

/// The presence overload's god mark is the viewer's own controller flag, and
/// the UUID overload's administrator predicate is a different one (Q876's
/// third finding).
///
/// `GetObjectPermissions`'s presence overload takes `sp.IsGod` at 999, which
/// `GodController.cs` 128 fills from the account level under the two mode keys
/// and 196 moves at every toggle. Ferroan hangs that controller off the viewer's
/// link at attach (`ferroan-region`'s `staff.rs` `god_controller`, 896–902), so
/// the door reads `viewer.link.god.is_god()` and not [`Scene::is_god_mode`]:
/// that is the settings rule the region installs from `StaffGate::is_god_mode`
/// (966–969), the constructor's answer and not the live flag, and it answers
/// false for a grid god on the shipped `[Permissions]` section whatever that
/// viewer's toggle does. The door read a pushed `DeleteRights.is_god` first,
/// which production login leaves at its default
/// (`ferroan-region`'s `circuit_dispatch.rs` 894–897), so the mark was false in
/// every shipped region and a qualifying estate owner's edit of another owner's
/// locked object was refused: 999 gives `sp.IsGod` the Modify bit, and
/// `object_mask` does not strip a lock from a god who is not the owner. The
/// UUID overload's `IsAdministrator` at 944 stays a separate predicate — the two
/// disagree for a grid god who has not toggled god mode on, which is the split
/// the plain scene below witnesses.
///
/// The case is the fixture's `grid-god-locked-nonowner`, recorded at Pin10:
/// `automatic_gods` with the account level 200, so the pin's `isGod` is true,
/// and the object is a stranger's and locked — its `ownerMask` is Copy and
/// Transfer alone (40960) and its `everyoneMask` folds to Transfer (8192), so
/// no Modify reaches a non-owner. All eight recorded decisions answer true
/// there. The viewer's controller is [`recorded_controller`]'s, which asserts
/// its two arrival flags against the recorded row rather than assuming them.
///
/// Both rules go on the map from one closure, as `install_agent_rules` puts one
/// `StaffGate` behind `set_administrator` and `set_god_mode`: the by-id actions
/// read `IsAdministrator` (944), whose handler is the same level test
/// (`staff.rs` 344–355 over `PermissionsModule.cs` 617–631), and the fixture's
/// case records `canEditById` true for want of it. The fold itself is the
/// region's to own and `staff.rs` tests it; what this case witnesses is that the
/// door reads the mark at all, that the mark it reads is the one the fixture's
/// `isGod` row says the pin had, and that the plain scene — the same object and
/// the same viewer, no rule installed — still answers the four presence
/// decisions while refusing the four by-id ones. The toggle's own motion is
/// [`a_live_god_toggle_reaches_the_presence_gates`]'s.
#[test]
fn the_presence_god_mark_is_the_viewer_s_own_controller_flag() {
    let fixture = recorded();
    let case = fixture
        .cases
        .iter()
        .find(|case| case.input.name == "grid-god-locked-nonowner")
        .expect("the fixture carries grid-god-locked-nonowner");
    assert!(
        case.expected.is_god,
        "the fixture records this case's presence as a god, which is the fact the \
         viewer's controller below carries"
    );
    assert!(
        !case.input.owns_object && !case.input.member && !case.input.friend_can_modify,
        "the case is a stranger to the object, so the god mark is the only arm left"
    );
    assert!(
        case.settings.serverside_object_permissions,
        "the case runs in the mode the region installs for it"
    );

    let input = &case.input;
    let masks = [
        input.base_mask,
        input.owner_mask,
        input.group_mask,
        input.everyone_mask,
    ];
    let want = recorded_decisions(&case.expected);
    // The four the presence overload answers and the four the UUID overload
    // answers, by index into [`DECISION_NAMES`].
    let presence = [0usize, 2, 6, 7];
    let by_id = [1usize, 3, 4, 5];

    // The scene with the rule, over a stranger's locked object and a viewer
    // holding neither a membership nor a grant.
    let (mut installed, ids) = region(input.flags, false, OWNER, GROUP, 1, masks);
    member_with_god(
        &mut installed,
        AGENT,
        HashMap::new(),
        &[],
        recorded_controller(case),
    );
    let god: crate::parcels::GodMode = Arc::new(|agent| agent == AGENT);
    let parcels = installed.parcels.clone().expect("the cover");
    parcels.set_god_mode(Arc::clone(&god));
    parcels.set_administrator(god);

    // And the same scene with neither rule installed, which is what a region
    // whose mode keys are off installs. The viewer is the same one, controller
    // and all, so the difference below is the rules alone.
    let (mut plain, plain_ids) = region(input.flags, false, OWNER, GROUP, 1, masks);
    member_with_god(
        &mut plain,
        AGENT,
        HashMap::new(),
        &[],
        recorded_controller(case),
    );
    assert_eq!(
        plain_ids, ids,
        "the two scenes are the same object, so the rule is the only difference"
    );

    let got = decisions(&installed, ids[0]);
    for ((name, want), got) in DECISION_NAMES.iter().zip(want).zip(got) {
        assert_eq!(
            got, want,
            "{name}: the pin's recorded answer for a god at 999"
        );
    }
    let plain_got = decisions(&plain, plain_ids[0]);
    for index in presence {
        assert!(
            plain_got[index],
            "{}: 999 reads the viewer's own flag, which no rule on the parcel map \
             touches, so a god still answers here with nothing installed",
            DECISION_NAMES[index]
        );
    }
    for index in by_id {
        assert!(
            !plain_got[index],
            "{}: 944 reads the administrator predicate, which is not installed \
             here, so the same viewer is refused on the by-id arm",
            DECISION_NAMES[index]
        );
    }
}

/// A viewer's own god-mode toggle reaches the presence-shaped gates, in both
/// directions, and the UUID administrator predicate does not move with it
/// (Q876's third finding).
///
/// The finding: `scene_permission_facts.rs` 474 read
/// [`Scene::is_god_mode`], the settings rule the region installs, for a viewer
/// whose controller had already moved. The pin moves the flag the presence
/// overload reads at `GodController.cs` 196 (`m_scenePresence.IsGod =
/// (m_godlevel >= 200)`, reached from `RequestGodMode` 213–222) and reads it
/// for another owner's locked object at `PermissionsModule.cs` 999, so a level
/// 200 account on a region with both mode keys off — where
/// `StaffGate::is_god_mode` (966–969) answers false whatever its toggle does —
/// was refused every presence-shaped gate after turning god mode on.
///
/// The two recorded rows are the pin's own A/B on that one key. Both are
/// `grid-god-*` cases over the same object, the same agent and the same account
/// level of 200; `grid-god-mode-off` differs from `grid-god-mode-on` in
/// `automatic_gods` alone, which the constructor reads and nothing else does
/// once the viewer has toggled. The comparison below is made on the recorded
/// JSON rather than on the narrowed [`RecordedInput`] above, so that a field
/// this file does not read cannot hide a difference between the two rows.
///
/// What the fixture records is therefore: arrival with the keys off, `IsGod`
/// false and the four presence decisions refusing (its own `expected` row); the
/// `on` step, `IsGod` true; and the eight decisions for that same row with
/// `IsGod` true (`grid-god-mode-on`'s `expected`). The toggle's effect on the
/// gates is the second read against the first, and the `off` step brings it
/// back, which is what says the door reads a live flag and not one it cached.
#[test]
fn a_live_god_toggle_reaches_the_presence_gates() {
    let fixture = recorded();
    let off = fixture
        .cases
        .iter()
        .find(|case| case.input.name == "grid-god-mode-off")
        .expect("the fixture carries grid-god-mode-off");
    let on = fixture
        .cases
        .iter()
        .find(|case| case.input.name == "grid-god-mode-on")
        .expect("the fixture carries grid-god-mode-on");
    assert!(
        !off.settings.automatic_gods && !off.settings.implicit_gods,
        "the finding's viewer: eligible by account level, with both mode keys off"
    );
    assert!(
        on.settings.automatic_gods && !on.settings.implicit_gods,
        "and the row that records the same object with the flag already on"
    );
    assert!(
        !off.input.owns_object && !off.input.member && !off.input.friend_can_modify,
        "both rows are a stranger to the object, so the god mark is the only arm \
         the four presence decisions can turn on"
    );

    // The recorded JSON, compared whole: the two `input` rows are equal but for
    // their names, and the two `settings` rows but for `automatic_gods`.
    let raw: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/permissions/objects.json"
    ))
    .expect("the recorded fixture parses");
    let row = |name: &str, key: &str| {
        raw["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|case| case["input"]["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the fixture carries {name}"))[key]
            .as_object()
            .expect("an object")
            .clone()
    };
    let mut off_input = row("grid-god-mode-off", "input");
    let mut on_input = row("grid-god-mode-on", "input");
    off_input.remove("name").expect("the row carries a name");
    on_input.remove("name").expect("the row carries a name");
    assert_eq!(
        off_input, on_input,
        "the two rows are one object, one agent and one set of masks, recorded \
         twice"
    );
    let mut off_settings = row("grid-god-mode-off", "settings");
    let mut on_settings = row("grid-god-mode-on", "settings");
    assert_eq!(
        off_settings.remove("automatic_gods"),
        Some(serde_json::Value::Bool(false)),
        "the key that differs"
    );
    assert_eq!(
        on_settings.remove("automatic_gods"),
        Some(serde_json::Value::Bool(true)),
        "the key that differs"
    );
    assert_eq!(off_settings, on_settings, "and no other setting");

    let input = &off.input;
    let masks = [
        input.base_mask,
        input.owner_mask,
        input.group_mask,
        input.everyone_mask,
    ];
    let (mut scene, ids) = region(input.flags, false, OWNER, GROUP, 1, masks);
    member_with_god(
        &mut scene,
        AGENT,
        HashMap::new(),
        &[],
        recorded_controller(off),
    );
    // The administrator rule only. The scene installs no god rule, which is the
    // finding's shape: both mode keys are off, so `StaffGate::is_god_mode`
    // answers false for this agent and would go on answering false after the
    // toggle below, and the four presence decisions have to follow the viewer's
    // own controller instead.
    let parcels = scene.parcels.clone().expect("the cover");
    parcels.set_administrator(Arc::new(|agent| agent == AGENT));

    let root = ids[0];
    let want_arrival = recorded_decisions(&off.expected);
    let want_god = recorded_decisions(&on.expected);
    let presence = [0usize, 2, 6, 7];
    let by_id = [1usize, 3, 4, 5];

    // Arrival, with the keys off: the pin's own recorded row for this viewer.
    assert_eq!(
        god_flags(&scene, AGENT),
        (false, false),
        "the premise: an eligible viewer under both mode keys off arrives not in \
         god mode"
    );
    let before = decisions(&scene, root);
    for ((name, want), got) in DECISION_NAMES.iter().zip(want_arrival).zip(before) {
        assert_eq!(got, want, "{name}: the pin's recorded arrival answer");
    }
    for index in presence {
        assert!(
            !before[index] && want_god[index],
            "{}: the recorded arrival row refuses this and the recorded god row \
             allows it, which is the pair the toggle below has to move",
            DECISION_NAMES[index]
        );
    }

    // The pin's `on` step, whose flags this case records.
    scene.apply_request_godlike_powers(AGENT, true);
    let step = &off.expected.god.on;
    assert_eq!(
        god_flags(&scene, AGENT),
        (step.is_god, step.is_viewer_ui_god),
        "the controller moved as the recorded step says"
    );
    let after = decisions(&scene, root);
    for ((name, want), got) in DECISION_NAMES.iter().zip(want_god).zip(after) {
        assert_eq!(
            got, want,
            "{name}: the pin's recorded answer for this same row with IsGod true, \
             which the toggle above reaches — 999 reads sp.IsGod and nothing else \
             the viewer carries"
        );
    }
    for index in by_id {
        assert_eq!(
            after[index], before[index],
            "{}: 944 reads IsAdministrator, which the toggle does not move",
            DECISION_NAMES[index]
        );
    }

    // And back: the `off` step returns the flags, and with them the four
    // presence decisions, which is what says the door reads a live flag.
    scene.apply_request_godlike_powers(AGENT, false);
    let step = &off.expected.god.off;
    assert_eq!(
        god_flags(&scene, AGENT),
        (step.is_god, step.is_viewer_ui_god),
        "the recorded off step"
    );
    let back = decisions(&scene, root);
    for ((name, want), got) in DECISION_NAMES.iter().zip(want_arrival).zip(back) {
        assert_eq!(got, want, "{name}: and the recorded arrival answer again");
    }
}
