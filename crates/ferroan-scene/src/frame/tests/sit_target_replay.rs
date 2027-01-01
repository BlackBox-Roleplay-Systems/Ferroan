// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q479's six sit-target calls driven through [`Scene::scene_call`], the door the
//! six host bindings reach: each test builds a frame, sends one call with its
//! arguments filled the way the binding marker's `args` letters fill
//! [`SceneArgs`], and compares the whole answer against the pin's own. The
//! reference is `LSLSystemAPI.cs` at Pin10 `7dbaf74dd6`
//! (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — `llSitTarget` 4038-4042 over
//! `PrimSetSitTarget` 4058-4068, `llAvatarOnSitTarget` 4069-4074, `llUnSit`
//! 4075-4095 over `HasParcelPowers` 11149-11164, `llLinkSitTarget` 4096-4101,
//! `llAvatarOnLinkSitTarget` 4103-4112, and `llSitOnLink` 21196-21252 over
//! `HasExperiencePermission` 21829-21844 and `GetScriptExperienceId`
//! 21814-21823.
//!
//! What these add over the pure value-rule tests beside the handlers is the
//! shipped path: the six dispatch arms, the handler bodies behind them, the
//! sit-target write through `ScriptFieldEdit::SitTarget` and what the store then
//! reads back, the claim and presence reads the two key answers make, the stand
//! through `Scene::stand_up_presence`, and `llSitOnLink`'s codes. What they are
//! not is a witness of the pin: every expected figure is read off the C# and
//! asserted here, so a handler that answers the pin's number for the wrong
//! reason still passes. The script oracle's recording of the same six calls and
//! the live bot sit/unseat comparison stay pending and are not claimed here
//! (docs/found/Q479.md).

use super::*;
use ferroan_scripting::SceneArgs;
use std::sync::Arc;

/// The row's fixed ids, a block no other test on this row uses.
const ST_ROOT: u128 = 0x479_0001;
const ST_CHILD: u128 = 0x479_0002;
const ST_FOREIGN: u128 = 0x479_0003;
const ST_AGENT: u128 = 0x479_0101;
const ST_SITTER: u128 = 0x479_0102;
const ST_GHOST: u128 = 0x479_0103;
const ST_NPC: u128 = 0x479_0104;
const ST_OWNER: u128 = 0x479_0201;
const ST_STRANGER: u128 = 0x479_0202;
/// A uuid the store does not carry, which is the pin's null host.
const ST_GONE: u128 = 0x479_0301;
/// The land powers' fixed ids: the group a group-owned parcel is marked to,
/// the estate's owner and one of its managers, and the god.
const ST_GROUP: u128 = 0x479_0401;
const ST_ESTATE_OWNER: u128 = 0x479_0402;
const ST_ESTATE_MANAGER: u128 = 0x479_0403;
const ST_GOD: u128 = 0x479_0404;
/// `UUID.Zero.ToString()`, the key every refusal answers for.
const ST_ZERO_KEY: &str = "00000000-0000-0000-0000-000000000000";

fn root_uuid() -> Uuid {
    Uuid::from_u128(ST_ROOT)
}

fn child_uuid() -> Uuid {
    Uuid::from_u128(ST_CHILD)
}

fn foreign_uuid() -> Uuid {
    Uuid::from_u128(ST_FOREIGN)
}

fn gone_uuid() -> Uuid {
    Uuid::from_u128(ST_GONE)
}

fn agent_uuid() -> Uuid {
    Uuid::from_u128(ST_AGENT)
}

fn sitter_uuid() -> Uuid {
    Uuid::from_u128(ST_SITTER)
}

fn ghost_uuid() -> Uuid {
    Uuid::from_u128(ST_GHOST)
}

fn npc_uuid() -> Uuid {
    Uuid::from_u128(ST_NPC)
}

fn owner_uuid() -> Uuid {
    Uuid::from_u128(ST_OWNER)
}

fn stranger_uuid() -> Uuid {
    Uuid::from_u128(ST_STRANGER)
}

fn group_uuid() -> Uuid {
    Uuid::from_u128(ST_GROUP)
}

fn estate_owner_uuid() -> Uuid {
    Uuid::from_u128(ST_ESTATE_OWNER)
}

fn estate_manager_uuid() -> Uuid {
    Uuid::from_u128(ST_ESTATE_MANAGER)
}

fn god_uuid() -> Uuid {
    Uuid::from_u128(ST_GOD)
}

/// The seat the sitters sit on and the parcel it sits on, the position every
/// stand-pose and land lookup in this row reads.
const ST_SEAT_AT: [f32; 3] = [128.0, 128.0, 25.0];

/// One stored part: a blank part with the uuid, link number, owner and position
/// the case names.
fn st_part(uuid: Uuid, link: i32, at: [f32; 3], owner: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.link_num = link;
    part.group_position = at;
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.owner_id = owner;
    part
}

/// The seat part: a root holding an explicit sit target, as the stand-pose
/// replay's seat is, because a manual sit reads one.
fn st_seat(uuid: Uuid, link: i32, at: [f32; 3], owner: Uuid) -> ObjectPart {
    let mut part = st_part(uuid, link, at, owner);
    part.sit_target_position = [0.0, 0.0, 0.5];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    part.sit_active_range = 0.0;
    part
}

fn st_group(parts: Vec<ObjectPart>) -> crate::ObjectGroup {
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// A frame holding the group the calls address. `object_scene` hands out local
/// ids 1, 2, 3, … in part order across the groups, so the first part of the
/// first group is 1.
fn st_frame(groups: Vec<crate::ObjectGroup>) -> Scene {
    object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0))
}

fn st_scene(parts: Vec<ObjectPart>) -> Scene {
    st_frame(vec![st_group(parts)])
}

/// One call, its arguments in the slots the marker's `args` letters fill: a `s`
/// and a `k` share the text slots, and the kinds keep their own order.
fn st_call(
    func: i32,
    owner: Uuid,
    texts: &[&str],
    ints: &[i32],
    vectors: &[[f32; 3]],
    rotations: &[[f32; 4]],
) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(owner),
        item: None,
        args: SceneArgs {
            texts: texts.iter().map(|text| text.as_bytes().to_vec()).collect(),
            ints: ints.to_vec(),
            vectors: vectors.to_vec(),
            rotations: rotations.to_vec(),
            ..SceneArgs::default()
        },
    }
}

/// Send one call and answer it, the way the frame thread answers the script
/// thread's request.
fn st_send(scene: &mut Scene, call: &SceneCall) -> SceneAnswer {
    scene.scene_call(call, None, None)
}

/// The answer every refusal of a `void` call gives, and the one a null host
/// gives for the three writers and `llUnSit`.
fn st_void() -> SceneAnswer {
    SceneAnswer::Value(SceneValue::Void)
}

/// The answer the pin's pose writes give — `llSetPos`, `llSetRot` and
/// `llSetLocalRot`: the void they return with `ScriptSleep(200)` behind it
/// (`LSLSystemAPI.cs` 1992, 2017 and 2024 at Pin10), which P4.23 (Q275)
/// carries on every path past the null host. [`st_void`] stays the refusals'
/// and the null host's answer. The figure is the production constant because
/// what this run measures is the write, not the number;
/// `frame/tests/sleeps_run.rs` anchors the number to
/// `fixtures/script-oracle/sleeps.txt`'s own `moves` section.
fn st_moved() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Void,
        sleep_ms: crate::sleeps::MOVE_SLEEP_MS,
        shout: None,
    }
}

/// `UUID.Zero.ToString()` as a key answer, the zero value of
/// `SceneObjectPart.SitTargetAvatar` (`SceneObjectPart.cs` 1619) and the pin's
/// answer for a host it does not carry.
fn st_no_sitter() -> SceneAnswer {
    SceneAnswer::Value(SceneValue::Key(ST_ZERO_KEY.as_bytes().to_vec()))
}

/// The key of one agent, the form `llAvatarOnSitTarget` answers a live claim in.
fn st_key(uuid: Uuid) -> SceneAnswer {
    SceneAnswer::Value(SceneValue::Key(uuid.to_string().into_bytes()))
}

/// Attach a viewer and arrive it, so `Scene::presences` holds the key: the two
/// readers treat a claim as a sitter only while the agent it names is a presence,
/// and `llUnSit` reads the seated avatar out of the same map.
fn st_arrive(scene: &mut Scene, agent: Uuid, at: [f32; 3]) {
    let feed = open_stored_viewer(scene, agent);
    let (reply, _stored) = pending();
    assert!(
        answer(
            Request::Arrive {
                agent,
                pose: pose_at(at),
                look_at: [1.0, 0.0, 0.0],
                active_group: None,
                reply,
            },
            scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the viewer arrived"
    );
    let _ = feed.take_avatar_packets(usize::MAX);
}

/// Seat an arrived agent through the viewer's own sit request, the path
/// `HandleAgentRequestSit` (3569-3605) runs. It is the viewer pipeline's door,
/// so it writes the presence's `Avatar::seat` record and the `SitTargetAvatar`
/// claim, and not the body's seat: the NPC pipeline is the writer of that one.
fn st_seat_agent(scene: &mut Scene, agent: Uuid, seat: Uuid) {
    apply(
        Inbound::SitRequest {
            agent,
            target: seat,
            offset: [0.0, 0.0, 0.0],
        },
        scene,
    );
    assert!(
        scene.presences[&agent].body.is_sitting(),
        "the sit seated {agent} on {seat}"
    );
    assert!(
        scene.presences[&agent].seat.is_some(),
        "the viewer pipeline holds the seat on the presence's own record"
    );
    assert!(
        scene.presences[&agent].body.sitting_on().is_none(),
        "and not on the body, which is the NPC pipeline's seat"
    );
    assert_eq!(
        scene.sit_claims.get(&seat),
        Some(&agent),
        "the sit claimed the part the way AddSittingAvatar does"
    );
}

/// A frame holding a seat owned by `seat_owner` and a second linkset owned by
/// `host_owner` — the two owners `llUnSit`'s parcel branch compares against
/// the land.
fn st_unsit_frame(seat_owner: Uuid, host_owner: Uuid) -> Scene {
    st_unsit_frame_at(ST_SEAT_AT, seat_owner, host_owner)
}

/// The same frame with the seat's root standing at `seat_at`, for the cases
/// that move or turn the seat after the sitter has boarded.
fn st_unsit_frame_at(seat_at: [f32; 3], seat_owner: Uuid, host_owner: Uuid) -> Scene {
    let seat = st_group(vec![st_seat(root_uuid(), 1, seat_at, seat_owner)]);
    let host = st_group(vec![st_part(
        foreign_uuid(),
        1,
        [64.0, 64.0, 25.0],
        host_owner,
    )]);
    st_frame(vec![seat, host])
}

/// The two parcels `llUnSit`'s land branch reads when the seat moves: the region
/// split at x = 132 m, the stranger's to the west and the host's owner's to the
/// east. The split falls on a four-metre cell edge — `ParcelMap::at_metres`
/// truncates a point to a whole metre and indexes the 4 m cell — so a seat whose
/// root stands at x = 128 m reads the stranger's parcel and one at x = 134 m
/// reads the owner's. The estate stands nil, as the builder leaves it, so only
/// the two owners can answer the branch.
fn st_split_land() -> crate::parcels::ParcelMap {
    crate::parcels::test_parcel_rects(&[
        crate::parcels::ParcelRect {
            min_x: 0,
            min_y: 0,
            max_x: 132,
            max_y: 256,
            owner: stranger_uuid(),
            group: Uuid::nil(),
            group_owned: false,
            name: "The stranger's west".into(),
        },
        crate::parcels::ParcelRect {
            min_x: 132,
            min_y: 0,
            max_x: 256,
            max_y: 256,
            owner: owner_uuid(),
            group: Uuid::nil(),
            group_owned: false,
            name: "The owner's east".into(),
        },
    ])
}

/// The group power's land: one parcel covering the region, the stranger's by
/// owner and marked to the group when `group_owned` holds — the two figures
/// `HasParcelPowers` (11154-11156) reads. The estate stands nil, as the
/// builder leaves it, so the estate power cannot answer for the group's.
fn st_group_land(group_owned: bool) -> crate::parcels::ParcelMap {
    crate::parcels::test_parcel_rects(&[crate::parcels::ParcelRect {
        min_x: 0,
        min_y: 0,
        max_x: 256,
        max_y: 256,
        owner: stranger_uuid(),
        group: group_uuid(),
        group_owned,
        name: "The group's land".into(),
    }])
}

/// `llSitTarget` (4038-4042) over `PrimSetSitTarget` (4058-4068): the call
/// answers the pin's `void` and the part it addresses holds an active target at
/// the clamped offset with the unit rotation, read back through the store the
/// edit wrote.
#[test]
fn ll_sit_target_writes_the_clamped_offset_and_unit_rotation() {
    let mut scene = st_scene(vec![st_part(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_SIT_TARGET,
            root_uuid(),
            &[],
            &[],
            &[[400.0, -2.0, 3.0]],
            &[[0.0, 0.0, 0.0, 2.0]],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llSitTarget answers the pin's void, which the LSL body at 4038-4042 \
         returns without value"
    );
    let facts = scene
        .objects
        .sit_facts(root_uuid())
        .expect("the part the store holds");
    assert!(
        facts.sit_target_set,
        "a non-zero offset is an active target (4058-4068 passes the flag only \
         for `offset != Vector3.Zero`)"
    );
    assert_eq!(
        facts.sit_target_position,
        [300.0, -2.0, 3.0],
        "Math.Clamp holds each axis to SL's [-300, 300] m (4061-4062)"
    );
    assert_eq!(
        facts.sit_target_rotation,
        [0.0, 0.0, 0.0, 1.0],
        "NormalizedRot (2028-2032) makes the length-two rotation unit"
    );
}

/// The same call at the zero vector: the pin's inactive target, which is the
/// zero offset at the identity rotation whatever rotation came with it.
#[test]
fn ll_sit_target_at_the_zero_offset_clears_the_target() {
    let mut part = st_part(root_uuid(), 1, ST_SEAT_AT, owner_uuid());
    part.sit_target_position = [0.0, 0.0, 0.5];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    let mut scene = st_scene(vec![part]);
    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_SIT_TARGET,
            root_uuid(),
            &[],
            &[],
            &[[0.0, 0.0, 0.0]],
            &[[0.0, 0.0, 0.6, 0.8]],
        ),
    );
    assert_eq!(answer, st_void(), "the clearing call answers the void too");
    let facts = scene
        .objects
        .sit_facts(root_uuid())
        .expect("the part the store holds");
    assert!(
        !facts.sit_target_set,
        "the zero offset is an inactive target (4058-4068)"
    );
    assert_eq!(
        facts.sit_target_position, [0.0; 3],
        "an inactive target is the zero offset"
    );
    assert_eq!(
        facts.sit_target_rotation,
        [0.0, 0.0, 0.0, 1.0],
        "an inactive target is the identity rotation, not the one that came with it"
    );
}

/// `llLinkSitTarget` (4096-4101) over `GetLinkParts`: the edit lands on every
/// part the link number selects and on nothing else, and a number no part
/// carries runs nothing at all — the pin's own answer for it.
#[test]
fn ll_link_sit_target_writes_only_the_parts_the_link_number_selects() {
    let parts = || {
        vec![
            st_part(root_uuid(), 1, ST_SEAT_AT, owner_uuid()),
            st_part(child_uuid(), 2, ST_SEAT_AT, owner_uuid()),
        ]
    };
    let offset = || [[0.0, 0.0, 0.5]];
    let rotation = || [[0.0, 0.0, 0.0, 1.0]];

    // Link 2 is the child alone.
    let mut scene = st_scene(parts());
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_LINK_SIT_TARGET,
                root_uuid(),
                &[],
                &[2],
                &offset(),
                &rotation()
            ),
        ),
        st_void()
    );
    assert!(
        scene
            .objects
            .sit_facts(child_uuid())
            .is_some_and(|facts| facts.sit_target_set),
        "link 2 selects the child, so the child holds a target"
    );
    assert!(
        !scene
            .objects
            .sit_facts(root_uuid())
            .is_some_and(|facts| facts.sit_target_set),
        "link 2 does not select the root, which the pin leaves alone"
    );

    // Link 3 is past the last prim of a two-part linkset, so nothing runs.
    let mut scene = st_scene(parts());
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_LINK_SIT_TARGET,
                root_uuid(),
                &[],
                &[3],
                &offset(),
                &rotation()
            ),
        ),
        st_void(),
        "a number past the last prim still answers the void"
    );
    for uuid in [root_uuid(), child_uuid()] {
        assert!(
            !scene
                .objects
                .sit_facts(uuid)
                .is_some_and(|facts| facts.sit_target_set),
            "a link number no part carries selects nothing, so {uuid} is untouched"
        );
    }

    // LINK_SET (-1) is every part of the linkset.
    let mut scene = st_scene(parts());
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_LINK_SIT_TARGET,
                root_uuid(),
                &[],
                &[-1],
                &offset(),
                &rotation()
            ),
        ),
        st_void()
    );
    for uuid in [root_uuid(), child_uuid()] {
        let facts = scene
            .objects
            .sit_facts(uuid)
            .expect("the part the store holds");
        assert!(facts.sit_target_set, "LINK_SET selects {uuid} too");
        assert_eq!(
            facts.sit_target_position,
            [0.0, 0.0, 0.5],
            "both selected parts hold the one edit"
        );
    }
}

/// `llAvatarOnSitTarget` (4069-4074): the claim the sit wrote is answered as the
/// agent's key while that agent is a presence, and as the zero key when there is
/// no claim or when the claim names an agent that has left — the reading
/// `sit_claim_active` takes for occupancy.
#[test]
fn ll_avatar_on_sit_target_reads_the_claim_while_the_agent_is_here() {
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);

    // No claim at all.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_AVATAR_ON_SIT_TARGET, root_uuid(), &[], &[], &[], &[])
        ),
        st_no_sitter(),
        "an unclaimed target answers the zero key"
    );

    // A claim whose agent is a presence.
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_AVATAR_ON_SIT_TARGET, root_uuid(), &[], &[], &[], &[])
        ),
        st_key(sitter_uuid()),
        "a live claim answers the sitter's key"
    );

    // The same claim with the sitter's presence removed: the pin's
    // `SitTargetAvatar` is never left behind by its own removal path, and the
    // read that filters a departed owner is the one `sit_claim_active` takes.
    scene.presences.remove(&sitter_uuid());
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_AVATAR_ON_SIT_TARGET, root_uuid(), &[], &[], &[], &[])
        ),
        st_no_sitter(),
        "a claim whose agent is no longer a presence answers the zero key"
    );

    // And the host the store does not carry answers the zero key before the
    // claim is read at all.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_AVATAR_ON_SIT_TARGET, gone_uuid(), &[], &[], &[], &[])
        ),
        st_no_sitter(),
        "a null host answers the zero key"
    );
}

/// `llAvatarOnLinkSitTarget` (4103-4112): the key of the first part the selection
/// holds whose claim is live, and the zero key when the selection holds no
/// sitter — including when a sitter sits on a part the selection does not reach.
#[test]
fn ll_avatar_on_link_sit_target_reads_the_first_selected_part_with_a_sitter() {
    let parts = || {
        vec![
            st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid()),
            st_seat(child_uuid(), 2, ST_SEAT_AT, owner_uuid()),
        ]
    };
    let read = |scene: &mut Scene, link: i32| {
        st_send(
            scene,
            &st_call(
                SCENE_AVATAR_ON_LINK_SIT_TARGET,
                root_uuid(),
                &[],
                &[link],
                &[],
                &[],
            ),
        )
    };

    // A sitter on the child, asked for the child: the child's key.
    let mut scene = st_scene(parts());
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), child_uuid());
    assert_eq!(
        read(&mut scene, 2),
        st_key(sitter_uuid()),
        "link 2 reaches the child, which holds the sitter"
    );

    // The same sitter asked for the root: the root's claim is empty, so the zero
    // key, even though a sitter is on the linkset.
    assert_eq!(
        read(&mut scene, 1),
        st_no_sitter(),
        "link 1 reaches the root alone, and the root is unclaimed"
    );

    // And LINK_SET, which reaches both parts: the root holds no claim, so the
    // child's is the one the walk answers.
    assert_eq!(
        read(&mut scene, -1),
        st_key(sitter_uuid()),
        "LINK_SET reaches the child, the only part of the two with a sitter"
    );

    // A claim whose agent has left is no sitter, so the selection answers the
    // zero key.
    scene.presences.remove(&sitter_uuid());
    assert_eq!(
        read(&mut scene, -1),
        st_no_sitter(),
        "a claim whose agent is gone is not a sitter"
    );

    // A null host answers the zero key before the selection is read.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_AVATAR_ON_LINK_SIT_TARGET,
                gone_uuid(),
                &[],
                &[-1],
                &[],
                &[]
            )
        ),
        st_no_sitter(),
        "a null host answers the zero key"
    );
}

/// `llUnSit` (4075-4095) at the branch that needs no land: the avatar sits on
/// the object the call addresses, so the host's group is the seat's group and
/// the stand runs — through `Scene::clear_seat`, the viewer pipeline's stand,
/// which releases the presence's seat record and the claim together.
#[test]
fn ll_un_sit_stands_the_sitter_on_the_object_it_addresses() {
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, stranger_uuid())]);
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            root_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llUnSit answers the pin's void (4075-4095)"
    );

    let avatar = scene.presences.get(&sitter_uuid()).expect("the sitter");
    assert!(
        !avatar.body.is_sitting(),
        "the sitter is standing, the seat released"
    );
    assert!(
        avatar.seat.is_none(),
        "the viewer's seat record went, the pin's ParentID = 0 (3358-3359)"
    );
    assert!(
        !scene.sit_claims.contains_key(&root_uuid()),
        "RemoveSittingAvatar (5892-5901) released the claim"
    );
}

/// The same stand on the NPC pipeline. `NPCModule.Sit` writes the seat on the
/// body (`Body::set_sit`, the pin's `ParentID` at 3924) and leaves the viewer's
/// record alone, so the call reads the seat across both and stands it through
/// `Scene::stand_up_presence`, the door the region's other NPC stands run
/// through. A stand that read only one of the two records would leave the other
/// seated with its claim held.
#[test]
fn ll_un_sit_stands_an_npc_through_the_npcs_own_door() {
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    let npc = create_npc(
        &mut scene,
        npc_input(Some(npc_uuid()), "Sitter", "Npc", ST_SEAT_AT),
    )
    .expect("the npc");
    assert!(
        npc_sit(&mut scene, npc, root_uuid()),
        "the NPC module seated the npc on the root"
    );
    let seated = scene.presences.get(&npc).expect("the presence");
    assert!(
        seated.body.sitting_on().is_some() && seated.seat.is_none(),
        "the NPC door holds the seat on the body and not on the viewer's record"
    );
    assert_eq!(
        scene.sit_claims.get(&root_uuid()),
        Some(&npc),
        "the sit claimed the part the way AddSittingAvatar does"
    );

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            root_uuid(),
            &[&npc.to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llUnSit answers the pin's void (4075-4095)"
    );

    let avatar = scene.presences.get(&npc).expect("the presence");
    assert!(!avatar.body.is_sitting(), "the npc is standing");
    assert!(
        avatar.body.sitting_on().is_none(),
        "the body holds no seat, the pin's ParentID = 0 (3358-3359)"
    );
    assert!(
        !scene.sit_claims.contains_key(&root_uuid()),
        "the stand released the claim"
    );
}

/// The land branch: the sitter is on another object, so the stand runs only when
/// the host's owner holds parcel powers over the parcel the avatar sits on — the
/// land's owner here, `HasParcelPowers` (11149-11164) at the agent's position
/// with a null `powers` argument.
#[test]
fn ll_un_sit_stands_the_sitter_when_the_host_owner_holds_the_parcel() {
    let mut scene = st_unsit_frame(stranger_uuid(), owner_uuid());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(owner_uuid(), 0)));
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());
    assert_eq!(
        scene.objects.describe(2).expect("the host part").owner_id,
        owner_uuid(),
        "the host linkset is the owner's, and the seat is the stranger's"
    );

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llUnSit answers the void whether it stood or not"
    );
    assert!(
        !scene.presences[&sitter_uuid()].body.is_sitting(),
        "the host's owner holds the parcel the sitter sits on, so the stand runs"
    );
    assert!(
        !scene.sit_claims.contains_key(&root_uuid()),
        "the stand released the seat's claim"
    );
}

/// The same frame with the land belonging to neither the host's owner nor the
/// estate: the parcel branch answers false and the sitter stays seated. There is
/// no owner case — the 4082 comment records that the owner is no exception, and
/// 4083 that Halcyon and YEngine have none either — so this silence is the pin's.
#[test]
fn ll_un_sit_leaves_the_sitter_alone_when_the_host_owner_holds_nothing() {
    let mut scene = st_unsit_frame(stranger_uuid(), owner_uuid());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(
        stranger_uuid(),
        0,
    )));
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "a refusal is the pin's silence, so the answer is the void"
    );
    let avatar = scene.presences.get(&sitter_uuid()).expect("the sitter");
    assert!(
        avatar.body.is_sitting(),
        "the host's owner holds no power over the stranger's parcel, so nobody \
         stands"
    );
    assert!(
        scene.sit_claims.contains_key(&root_uuid()),
        "the seat keeps its claim"
    );
}

/// The group power: `HasParcelPowers` (11154-11156) answers true when the
/// parcel is group-owned and its `GroupID` is the user's, so a host the group
/// owns stands the sitter on land a stranger owns and holds no part of.
#[test]
fn ll_un_sit_stands_the_sitter_on_a_group_owned_parcel() {
    let mut scene = st_unsit_frame(stranger_uuid(), group_uuid());
    scene.parcels = Some(Arc::new(st_group_land(true)));
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());
    assert_eq!(
        scene.objects.describe(2).expect("the host part").owner_id,
        group_uuid(),
        "the host linkset is the group's own, and the parcel is the stranger's"
    );

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llUnSit answers the void whether it stood or not"
    );
    assert!(
        !scene.presences[&sitter_uuid()].body.is_sitting(),
        "the host's owner is the group-owned parcel's group, so the stand runs"
    );
    assert!(
        !scene.sit_claims.contains_key(&root_uuid()),
        "the stand released the seat's claim"
    );
}

/// The same group on land that carries no group-owned mark: the mark gates
/// the group comparison at 11154, so a group match alone is no power and the
/// sitter stays seated — the half of the branch the case above cannot see.
#[test]
fn ll_un_sit_refuses_a_group_match_on_land_not_group_owned() {
    let mut scene = st_unsit_frame(stranger_uuid(), group_uuid());
    scene.parcels = Some(Arc::new(st_group_land(false)));
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "a refusal is the pin's silence, so the answer is the void"
    );
    let avatar = scene.presences.get(&sitter_uuid()).expect("the sitter");
    assert!(
        avatar.body.is_sitting(),
        "the parcel names the group but carries no group-owned mark, so nobody \
         stands"
    );
    assert!(
        scene.sit_claims.contains_key(&root_uuid()),
        "the seat keeps its claim"
    );
}

/// The estate power: `HasParcelPowers` (11162) reads
/// `EstateSettings.IsEstateManagerOrOwner` (`EstateSettings.cs` 376-379) —
/// the estate's owner or one of its managers — so either, as the host's owner,
/// stands the sitter on land whose parcel belongs to neither of them.
#[test]
fn ll_un_sit_stands_the_sitter_on_the_estate_owner_or_a_manager() {
    for holder in [estate_owner_uuid(), estate_manager_uuid()] {
        let mut scene = st_unsit_frame(stranger_uuid(), holder);
        let map = crate::parcels::test_parcel_cover(stranger_uuid(), 0);
        map.set_estate(
            Some(estate_owner_uuid()),
            vec![estate_manager_uuid()],
            false,
        );
        scene.parcels = Some(Arc::new(map));
        st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
        st_seat_agent(&mut scene, sitter_uuid(), root_uuid());

        let answer = st_send(
            &mut scene,
            &st_call(
                SCENE_UN_SIT,
                foreign_uuid(),
                &[&sitter_uuid().to_string()],
                &[],
                &[],
                &[],
            ),
        );
        assert_eq!(
            answer,
            st_void(),
            "llUnSit answers the void whether it stood or not"
        );
        assert!(
            !scene.presences[&sitter_uuid()].body.is_sitting(),
            "{holder} holds the estate's power, so the stand runs"
        );
        assert!(
            !scene.sit_claims.contains_key(&root_uuid()),
            "the stand released the seat's claim"
        );
    }
}

/// The god power: `HasParcelPowers` returns `World.Permissions.IsGod(user)`
/// at 11163, the rule the region installs and [`crate::parcels::ParcelMap::set_god_mode`]
/// carries; the god, as the host's owner, stands the sitter on land that is
/// the stranger's parcel and no estate's.
#[test]
fn ll_un_sit_stands_the_sitter_on_a_god() {
    let mut scene = st_unsit_frame(stranger_uuid(), god_uuid());
    let map = crate::parcels::test_parcel_cover(stranger_uuid(), 0);
    let god: crate::parcels::GodMode = Arc::new(|agent| agent == god_uuid());
    map.set_god_mode(god);
    scene.parcels = Some(Arc::new(map));
    st_arrive(&mut scene, sitter_uuid(), ST_SEAT_AT);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llUnSit answers the void whether it stood or not"
    );
    assert!(
        !scene.presences[&sitter_uuid()].body.is_sitting(),
        "the host's owner is the god the region's rule marks, so the stand runs"
    );
    assert!(
        !scene.sit_claims.contains_key(&root_uuid()),
        "the stand released the seat's claim"
    );
}

/// `llUnSit`'s land branch reads `sp.AbsolutePosition` (4091-4092), and the
/// seated getter behind it (`ScenePresence.cs` 812-819) recomposes that point
/// from the seat's stored root position and rotation on every call. A seat the
/// script has moved therefore stands or refuses on the parcel the sitter is on
/// now: the root here walks 6 m east, from the stranger's west onto the owner's
/// east, and the stand runs. The pose the sit wrote still holds the boarding
/// point, so a handler reading that stands nobody — and this case with its
/// mirror below rules that reading out in both directions.
#[test]
fn ll_un_sit_reads_the_parcel_the_seat_stands_on_after_it_moved() {
    let mut scene = st_unsit_frame_at([128.0, 128.0, 25.0], stranger_uuid(), owner_uuid());
    scene.parcels = Some(Arc::new(st_split_land()));
    st_arrive(&mut scene, sitter_uuid(), [128.0, 128.0, 25.0]);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());

    // `llSetPos` on the seat's own root: `SetPrimLocalPos` (7583-7600) through
    // `UpdateGroupPosition`, a 6 m move inside the handler's 10 m cap.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_SET_POS,
                root_uuid(),
                &[],
                &[],
                &[[134.0, 128.0, 25.0]],
                &[]
            ),
        ),
        st_moved(),
        "llSetPos answers the pin's void with its sleep"
    );
    assert_eq!(
        scene
            .objects
            .sit_facts(root_uuid())
            .expect("the seat's facts")
            .group_absolute,
        [134.0, 128.0, 25.0],
        "the store the land point reads holds the seat's new root position"
    );
    assert!(
        scene.presences[&sitter_uuid()].pose.position[0] < 132.0,
        "the pose still holds the boarding point, which is not the land point"
    );

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "llUnSit answers the void whether it stood or not"
    );
    assert!(
        !scene.presences[&sitter_uuid()].body.is_sitting(),
        "the sitter stands on the host's owner's parcel now, so the stand runs"
    );
    assert!(
        !scene.sit_claims.contains_key(&root_uuid()),
        "the stand released the seat's claim"
    );
}

/// The mirror: the seat walks 6 m west, off the owner's east onto the stranger's
/// west, and nobody stands. A handler reading the pose the sit wrote reads the
/// boarding point on the owner's land and stands the sitter the pin leaves
/// alone.
#[test]
fn ll_un_sit_refuses_when_the_seat_moves_off_the_host_owner_s_parcel() {
    let mut scene = st_unsit_frame_at([134.0, 128.0, 25.0], stranger_uuid(), owner_uuid());
    scene.parcels = Some(Arc::new(st_split_land()));
    st_arrive(&mut scene, sitter_uuid(), [134.0, 128.0, 25.0]);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());
    assert!(
        scene.presences[&sitter_uuid()].pose.position[0] >= 132.0,
        "the sitter boarded on the owner's east"
    );

    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_SET_POS,
                root_uuid(),
                &[],
                &[],
                &[[128.0, 128.0, 25.0]],
                &[]
            ),
        ),
        st_moved(),
        "llSetPos answers the pin's void with its sleep"
    );
    assert!(
        scene.presences[&sitter_uuid()].pose.position[0] >= 132.0,
        "the pose still holds the boarding point, on the owner's land"
    );

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "a refusal is the pin's silence, so the answer is the void"
    );
    let avatar = scene.presences.get(&sitter_uuid()).expect("the sitter");
    assert!(
        avatar.body.is_sitting(),
        "the sitter stands on the stranger's parcel now, so nobody stands"
    );
    assert!(
        scene.sit_claims.contains_key(&root_uuid()),
        "the seat keeps its claim"
    );
}

/// The rotation term of the same getter: the seated point turns the seat offset
/// by the root's *current* `RotationOffset` (812-819), so `llSetRot` on the
/// seat's root carries the sitter across the split without the root moving at
/// all. This seat's target stands 4 m east of the root, so the sitter boards on
/// the owner's east, and a quarter turn about z puts the seat 4 m north of the
/// root — x = 128 m, the stranger's west — so nobody stands.
#[test]
fn ll_un_sit_reads_the_turned_offset_after_the_root_turned() {
    let mut seat = st_seat(root_uuid(), 1, [128.0, 128.0, 25.0], stranger_uuid());
    seat.sit_target_position = [4.0, 0.0, 0.5];
    let mut scene = st_frame(vec![
        st_group(vec![seat]),
        st_group(vec![st_part(
            foreign_uuid(),
            1,
            [64.0, 64.0, 25.0],
            owner_uuid(),
        )]),
    ]);
    scene.parcels = Some(Arc::new(st_split_land()));
    st_arrive(&mut scene, sitter_uuid(), [128.0, 128.0, 25.0]);
    st_seat_agent(&mut scene, sitter_uuid(), root_uuid());
    assert!(
        scene.presences[&sitter_uuid()].pose.position[0] >= 132.0,
        "the seat target stands 4 m east of the root, so the sitter boarded on \
         the owner's east"
    );

    // `llSetRot` on the seat's own root: `UpdateGroupRotationR` (2006-2018),
    // the quarter turn `NormalizedRot` (2028-2032) leaves unit. `FRAC_1_SQRT_2`
    // is the constant rather than the decimal a script would write, so the
    // approximate-constant lint does not fire on it; both round to the same
    // `f32`, `0x3f3504f3`.
    let quarter = [
        0.0,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    ];
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_SET_ROT, root_uuid(), &[], &[], &[], &[quarter]),
        ),
        st_moved(),
        "llSetRot answers the pin's void with its sleep"
    );
    assert_ne!(
        scene
            .objects
            .sit_facts(root_uuid())
            .expect("the seat's facts")
            .root_rotation,
        [0.0, 0.0, 0.0, 1.0],
        "the root turned, and the store the land point reads holds the new \
         rotation"
    );
    assert!(
        scene.presences[&sitter_uuid()].pose.position[0] >= 132.0,
        "the pose still holds the unturned boarding point"
    );

    let answer = st_send(
        &mut scene,
        &st_call(
            SCENE_UN_SIT,
            foreign_uuid(),
            &[&sitter_uuid().to_string()],
            &[],
            &[],
            &[],
        ),
    );
    assert_eq!(
        answer,
        st_void(),
        "a refusal is the pin's silence, so the answer is the void"
    );
    let avatar = scene.presences.get(&sitter_uuid()).expect("the sitter");
    assert!(
        avatar.body.is_sitting(),
        "the turned seat stands on the stranger's west, so nobody stands"
    );
    assert!(
        scene.sit_claims.contains_key(&root_uuid()),
        "the seat keeps its claim"
    );
}

/// The six refusals that stand nobody: a host the store does not carry, no key
/// argument, an empty key, a key the grammar refuses, a key naming no presence,
/// and a presence seated on nothing. Each answers the void and leaves the one
/// sitter of the frame exactly as it was.
#[test]
fn ll_un_sit_stands_nobody_on_the_calls_that_name_no_sitter() {
    let seated = |scene: &mut Scene| {
        st_arrive(scene, sitter_uuid(), ST_SEAT_AT);
        st_seat_agent(scene, sitter_uuid(), root_uuid());
    };
    let sitter_still_seated = |scene: &Scene| {
        assert!(
            scene.presences[&sitter_uuid()].body.is_sitting(),
            "the refusal left the sitter seated"
        );
        assert!(
            scene.sit_claims.contains_key(&root_uuid()),
            "the refusal left the claim"
        );
    };

    // A host the store does not carry.
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    seated(&mut scene);
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_UN_SIT,
                gone_uuid(),
                &[&sitter_uuid().to_string()],
                &[],
                &[],
                &[]
            ),
        ),
        st_void()
    );
    sitter_still_seated(&scene);

    // No key argument at all, and an empty one.
    let no_keys: [&[&str]; 2] = [&[], &[""]];
    for texts in no_keys {
        let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
        seated(&mut scene);
        assert_eq!(
            st_send(
                &mut scene,
                &st_call(SCENE_UN_SIT, root_uuid(), texts, &[], &[], &[])
            ),
            st_void(),
            "{texts:?} stands nobody"
        );
        sitter_still_seated(&scene);
    }

    // A key the grammar refuses, which `UUID.TryParse` (the 4078 parse) answers
    // false to and which names no presence either way.
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    seated(&mut scene);
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_UN_SIT, root_uuid(), &["not-a-key"], &[], &[], &[])
        ),
        st_void()
    );
    sitter_still_seated(&scene);

    // A key naming a uuid that is no presence.
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    seated(&mut scene);
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_UN_SIT,
                root_uuid(),
                &[&ghost_uuid().to_string()],
                &[],
                &[],
                &[]
            ),
        ),
        st_void()
    );
    sitter_still_seated(&scene);

    // A presence seated on nothing, which is the pin's `ParentID == 0`.
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    st_arrive(&mut scene, agent_uuid(), ST_SEAT_AT);
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_UN_SIT,
                root_uuid(),
                &[&agent_uuid().to_string()],
                &[],
                &[],
                &[]
            ),
        ),
        st_void()
    );
    assert!(
        !scene.presences[&agent_uuid()].body.is_sitting(),
        "an avatar that never sat is not stood"
    );

    // The frame whose land branch stands: the host's owner holds the parcel the
    // seat is on, the seat is the stranger's, and the sitter is the one seated.
    // A stand keyed on the land rather than on the argument runs here, so this
    // is the refusal that tells the two apart — 4079's `sp == null` returns
    // before the land is read at all.
    let mut scene = st_unsit_frame(stranger_uuid(), owner_uuid());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(owner_uuid(), 0)));
    seated(&mut scene);
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_UN_SIT,
                foreign_uuid(),
                &[&ghost_uuid().to_string()],
                &[],
                &[],
                &[]
            ),
        ),
        st_void()
    );
    sitter_still_seated(&scene);
}

/// `llSitOnLink` (21196-21252): the codes the row carries. An id the grammar
/// refuses is the pin's -1, a null host the same -1, and any id it accepts is
/// -3 — `XP_ERROR_NOT_EXPERIENCE`, refused by `HasExperiencePermission`
/// (21829-21844) at 21833 through `GetScriptExperienceId` (21814-21823), which
/// answers `UUID.Zero` for every script no experience was bound to. The zero key
/// parses, so it is a parseable id the gate refuses at 21831 and it answers -3
/// like any other.
///
/// The sit path behind the gate — the -2, -1 and 0 codes at 21216-21250 — is
/// unreachable while the script host registers no experience adapter
/// (21799-21805), so the `experience_id` the store carries on the item is never
/// read here, and this row records the gate rather than carrying dead branches
/// for it. These assertions are the handlers' own codes read off
/// the pin; they are not a capture of it, and the recording stays pending.
#[test]
fn ll_sit_on_link_answers_the_gate_s_codes() {
    let mut scene = st_scene(vec![st_part(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);

    // A null host: -1 before anything is read.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_SIT_ON_LINK,
                gone_uuid(),
                &[&sitter_uuid().to_string()],
                &[1],
                &[],
                &[]
            ),
        ),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "a null host answers the pin's -1"
    );

    // No key argument, and a key the grammar refuses: both -1.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(SCENE_SIT_ON_LINK, root_uuid(), &[], &[1], &[], &[])
        ),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "a call with no key answers -1"
    );
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_SIT_ON_LINK,
                root_uuid(),
                &["not-a-key"],
                &[1],
                &[],
                &[]
            )
        ),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "an id UUID.TryParse refuses answers -1"
    );

    // Every id the grammar accepts is the gate's refusal, -3.
    for id in [
        sitter_uuid(),
        agent_uuid(),
        ghost_uuid(),
        Uuid::nil(),
        Uuid::from_u128(u128::MAX),
    ] {
        assert_eq!(
            st_send(
                &mut scene,
                &st_call(
                    SCENE_SIT_ON_LINK,
                    root_uuid(),
                    &[&id.to_string()],
                    &[1],
                    &[],
                    &[]
                ),
            ),
            SceneAnswer::Value(SceneValue::Int(-3)),
            "{id} parses, so the experience gate refuses it at 21833 and the \
             answer is XP_ERROR_NOT_EXPERIENCE"
        );
    }

    // The link number is the second argument and the gate does not read it, so
    // a link the linkset does not carry changes nothing.
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_SIT_ON_LINK,
                root_uuid(),
                &[&sitter_uuid().to_string()],
                &[9],
                &[],
                &[]
            ),
        ),
        SceneAnswer::Value(SceneValue::Int(-3)),
        "the refusal comes before the sit path reads the link"
    );
}

/// The null host on the six calls at once: the three writers and `llUnSit`
/// answer the `void` the pin's return gives them, the two readers answer the
/// zero key, and `llSitOnLink` answers -1. A uuid the store does not carry is
/// the pin's null host, which its own bodies check first.
#[test]
fn the_null_host_answers_silently_on_all_six() {
    let mut scene = st_scene(vec![st_seat(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    let gone = gone_uuid();
    let sitter = sitter_uuid().to_string();

    let writers: [(i32, &[&str], &[i32]); 3] = [
        (SCENE_SIT_TARGET, &[], &[]),
        (SCENE_LINK_SIT_TARGET, &[], &[1]),
        (SCENE_UN_SIT, &[sitter.as_str()], &[]),
    ];
    for (func, texts, ints) in writers {
        assert_eq!(
            st_send(
                &mut scene,
                &st_call(
                    func,
                    gone,
                    texts,
                    ints,
                    &[[0.0, 0.0, 0.5]],
                    &[[0.0, 0.0, 0.0, 1.0]]
                )
            ),
            st_void(),
            "{func} answers the void for a host the store does not carry"
        );
    }
    for func in [SCENE_AVATAR_ON_SIT_TARGET, SCENE_AVATAR_ON_LINK_SIT_TARGET] {
        assert_eq!(
            st_send(&mut scene, &st_call(func, gone, &[], &[1], &[], &[])),
            st_no_sitter(),
            "{func} answers the zero key for a host the store does not carry"
        );
    }
    assert_eq!(
        st_send(
            &mut scene,
            &st_call(
                SCENE_SIT_ON_LINK,
                gone,
                &[sitter.as_str()][..],
                &[1],
                &[],
                &[]
            )
        ),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "llSitOnLink answers -1 for a null host"
    );
}

/// The four calls whose marker carries an argument the handler reads answer
/// `SceneAnswer::Failed` with their own words when the argument is not there,
/// rather than reading a default: the C side always sends the marker's letters,
/// so this is the shape a wrong marker would take, and the message names the
/// call and the argument.
#[test]
fn the_calls_that_need_an_argument_refuse_a_call_without_one() {
    let mut scene = st_scene(vec![st_part(root_uuid(), 1, ST_SEAT_AT, owner_uuid())]);
    let host = root_uuid();

    let cases: Vec<(SceneCall, &str)> = vec![
        (
            st_call(
                SCENE_SIT_TARGET,
                host,
                &[],
                &[],
                &[],
                &[[0.0, 0.0, 0.0, 1.0]],
            ),
            "llSitTarget arrived without its offset",
        ),
        (
            st_call(SCENE_SIT_TARGET, host, &[], &[], &[[0.0, 0.0, 0.5]], &[]),
            "llSitTarget arrived without its rotation",
        ),
        (
            st_call(
                SCENE_LINK_SIT_TARGET,
                host,
                &[],
                &[],
                &[[0.0, 0.0, 0.5]],
                &[[0.0, 0.0, 0.0, 1.0]],
            ),
            "llLinkSitTarget arrived without its link number",
        ),
        (
            st_call(SCENE_AVATAR_ON_LINK_SIT_TARGET, host, &[], &[], &[], &[]),
            "llAvatarOnLinkSitTarget arrived without its link number",
        ),
    ];
    for (call, message) in cases {
        match st_send(&mut scene, &call) {
            SceneAnswer::Failed(text) => assert_eq!(
                text, message,
                "the refusal of scene call {} names the call and the argument it read",
                call.func
            ),
            other => panic!(
                "scene call {} refused with {other:?}, not a Failed",
                call.func
            ),
        }
    }
}
