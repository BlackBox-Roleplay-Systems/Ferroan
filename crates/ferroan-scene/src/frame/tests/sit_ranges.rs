// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q542's (P4.G21.3) proof of the ten sit-range and stand-target calls: what
//! each of the four writers stores, what each of the four readers answers when
//! nothing was stored, the one bound the pin puts on either writer and the four
//! it puts on none, the parts each link number selects, and the sit and the
//! stand the two written fields decide.
//!
//! The rig is the raw [`Scene`] [`object_scene`] builds, as [`super::ossl_health`]
//! builds its own, and every call below goes through `Scene::scene_call` — the
//! frame's own dispatch, the match this row added its ten arms to — so what these
//! tests witness is the wiring and not a copy of it standing beside the original
//! and never read against it. All ten handlers are [`Scene`] methods and the
//! arms add nothing they read beyond reaching them: `object_scene` admits the
//! group the pin's `m_host` stands in for and hands out the local ids in part
//! order, the presence is the pin's `ScenePresence`, and the sit and the stand
//! are driven through [`Scene::handle_agent_request_sit`] and
//! [`Scene::stand_up_presence`], the two the NPC module's `Sit` and `Stand`
//! reach.
//!
//! No script thread is installed here, and the depth that leaves is carried by
//! a file in another crate rather than left open.
//! `crates/ferroan-scripting/tests/sit_range_bindings.rs` rez's one Lua script
//! that calls all ten names in the markers' id order, each with operands no
//! other call's could be confused with, and compares every `SceneCall` its
//! recording bridge keeps — the id and the whole argument block — against the
//! operands the ten `.cpp` fragments read off the stack, so a wrong slot, a
//! wrong kind or a count a fragment never set fails there instead of passing
//! everywhere. [`super::sit_ranges_replay`] reads the recording and compares
//! its lines but runs no LSL, so the fifty-four `said` lines stay bound by
//! their count and by the source's hash; the binding test reaches the same ten
//! names from the other end, and neither reaches a run that says the recording's
//! lines through Ferroan's own compiler. What is installed below lands a write
//! inside the call, so the next line of a test reads it back, which is what
//! makes the sit and the stand witness the write and not a queued one.
//!
//! The recording these mirror is `fixtures/script-oracle/sit-ranges.txt`, made at
//! Pin10 from the pin's own bodies; the Rust compare is
//! [`super::sit_ranges_replay`]. Every figure asserted here is the pin's, read
//! off `LSLSystemAPI.cs` 11930, 11933, 12843-12848, 12851-12859, 12862-12868,
//! 12871-12879, 14162, 14165-14170, 14173 and 14176-14180 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, over `GetLinkParts` 7050-7080,
//! `OsslSingleLinkPart` 12599-12604 and the sit and stand legs of
//! `ScenePresence.cs` 3438-3605 and 3334-3436.
//!
//! Two of the ten are not this row's to write. `osGetSitTargetPos` and
//! `osGetSitTargetRot` read `SitTargetPosition` and `SitTargetOrientation`, which
//! belong to Q479's sit-target row and which nothing here changes, so their cases
//! below are the figures the rig puts there by hand and the identity a part no
//! sit-target writer touched carries.

use super::*;

use ferroan_scripting::SceneArgs;

/// The ids this module names, in a block no other test in the crate uses.
const ROOT_ID: u128 = 0x542_0000_0000_0000_0010;
const CHILD_ID: u128 = 0x542_0000_0000_0000_0011;
const LONE_ID: u128 = 0x542_0000_0000_0000_0012;
const GONE_ID: u128 = 0x542_0000_0000_0000_0013;
const AGENT_ID: u128 = 0x542_0000_0000_0000_0001;

/// The group position every part of every rig here carries, so a distance is a
/// difference of x alone and the sit's range test has one axis to bound.
const RIG_AT: [f32; 3] = [128.0, 128.0, 25.0];

/// The child's offset from the root, two metres along x: the rig's two parts are
/// far enough apart for a per-part write to be told from a group-wide one, and
/// close enough that both stay inside a four-metre range.
const CHILD_OFFSET: [f32; 3] = [2.0, 0.0, 0.0];

/// The range the sit cases bound with, and the three distances either side of it:
/// 3 m inside, 4 m exactly on the bound and 5 m outside.
const RANGE: f32 = 4.0;
const INSIDE: [f32; 3] = [RIG_AT[0] + 3.0, RIG_AT[1], RIG_AT[2]];
const ON_THE_BOUND: [f32; 3] = [RIG_AT[0] + RANGE, RIG_AT[1], RIG_AT[2]];
const OUTSIDE: [f32; 3] = [RIG_AT[0] + 5.0, RIG_AT[1], RIG_AT[2]];

/// The pin's link constants, `LSLSystemAPI.cs` 7420-7424, of which
/// [`Scene::scene_single_link_part`] refuses the first three.
const LINK_SET: i32 = -1;
const LINK_ALL_OTHERS: i32 = -2;
const LINK_ALL_CHILDREN: i32 = -3;
const LINK_THIS: i32 = -4;
const LINK_ROOT: i32 = 1;

/// The pin's answer for a link number that selects nothing on
/// `osGetLinkSitActiveRange`: `int.MinValue` widened into the body's declared
/// `float`, exact in binary32 and neither a NaN nor `0f`.
const LINK_RANGE_SENTINEL: f32 = i32::MIN as f32;

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn agent() -> Uuid {
    id(AGENT_ID)
}

/// One part of the rig: a sit target set, no range and no stand offset, which is
/// what a part `SetSitTarget` took and nothing else touched carries. The sit
/// target is set on every part of every rig here so the sit cases take the target
/// branch at `ScenePresence.cs` 3503-3517 and the range test at 3489-3498 is the
/// whole of what decides them; the physics shape and the direct sit's ten-metre
/// reach, which that branch skips, are Q199a's.
fn rig_part(uuid: u128, link_num: i32, offset: [f32; 3]) -> crate::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = id(uuid);
    part.link_num = link_num;
    part.group_position = RIG_AT;
    part.offset = offset;
    part.shape.pcode = 1;
    part.shape.scale = [2.0, 2.0, 1.0];
    part.sit_target_active = true;
    part.sit_target_position = [0.0, 0.0, 0.5];
    part
}

fn rig_group(parts: Vec<crate::ObjectPart>) -> crate::ObjectGroup {
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The root-and-child linkset the link-number cases run over. The child carries
/// the offset, so `link_parts` sorts it second and a per-part write is visible in
/// the child's own figure and not in the root's.
fn linkset_scene() -> Scene {
    let group = rig_group(vec![
        rig_part(ROOT_ID, LINK_ROOT, [0.0; 3]),
        rig_part(CHILD_ID, 2, CHILD_OFFSET),
    ]);
    let scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    assert_eq!(
        scene.objects.local_id_of_uuid(id(ROOT_ID)),
        Some(1),
        "the root"
    );
    assert_eq!(
        scene.objects.local_id_of_uuid(id(CHILD_ID)),
        Some(2),
        "the child"
    );
    scene
}

/// The lone part the sit cases run over. A group of one still answers
/// [`StoredScene::group_local_ids`](crate::stored_scene::StoredScene::group_local_ids)
/// with its own row, so the link forms below reach it exactly as they reach a
/// linkset's root, and `find_next_available_sit_target`'s "a group of one has no
/// other target to find" leg (3451-3453) keeps a refusal below about this part
/// and not about a sibling.
fn lone_scene() -> Scene {
    let group = rig_group(vec![rig_part(LONE_ID, LINK_ROOT, [0.0; 3])]);
    let scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    assert_eq!(
        scene.objects.local_id_of_uuid(id(LONE_ID)),
        Some(1),
        "the lone part"
    );
    scene
}

/// A scene with one presence standing at `at`, which is the pose
/// [`Scene::handle_agent_request_sit`] measures the sit range from: 3493-3498
/// reads `AbsolutePosition`, and Ferroan's parts hold no actor, so the pose is
/// the whole of it. A scene with no presence here answers nothing at all, because
/// the same leg reads the presence and returns when it is absent.
fn with_stander(scene: Scene, at: [f32; 3]) -> Scene {
    let mut scene = scene;
    let avatar = Avatar::new(agent(), pose_at(at), false, serials());
    scene.presences.insert(agent(), avatar);
    scene
}

/// The call one of the ten raises for `func`, over the part `owner` names. The
/// session and the item are the ones the frame's own arms carry and no handler
/// here reads.
fn call(func: i32, owner: u128, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(id(owner)),
        item: None,
        args,
    }
}

fn with_int(value: i32) -> SceneArgs {
    SceneArgs {
        ints: vec![value],
        ..SceneArgs::default()
    }
}

fn with_float(value: f32) -> SceneArgs {
    SceneArgs {
        floats: vec![value],
        ..SceneArgs::default()
    }
}

fn with_vector(value: [f32; 3]) -> SceneArgs {
    SceneArgs {
        vectors: vec![value],
        ..SceneArgs::default()
    }
}

fn link_range_call(link: i32, range: f32) -> SceneArgs {
    SceneArgs {
        ints: vec![link],
        floats: vec![range],
        ..SceneArgs::default()
    }
}

fn link_stand_call(link: i32, offset: [f32; 3]) -> SceneArgs {
    SceneArgs {
        ints: vec![link],
        vectors: vec![offset],
        ..SceneArgs::default()
    }
}

/// The shipping path: `frame.rs`'s own `scene_call`, the match the region's
/// scene-call handler reaches through and the one this row added ten arms to.
///
/// This file used to carry its own copy of those ten arms, which made every
/// test here a witness of the handlers and not of the wiring: an arm swapped
/// for a neighbour's, or a handler reached under the wrong id, would have
/// passed all of them, because the copy and the original would have disagreed
/// and neither would have been read against the other. `ossl_health_replay.rs`
/// 784 and `move_hover_buoyancy.rs` 163 already call the real one, so this is
/// the shape the neighbours carry and not a new one. The `None, None` pair is
/// the direct-call path the method's own document names -- no heightmap for a
/// call that does not sample the ground, no physics worker for a call that does
/// not read the actors -- which is every one of the ten.
fn dispatch(scene: &mut Scene, request: &SceneCall) -> SceneAnswer {
    scene.scene_call(request, None, None)
}

/// The answer `func` over `owner` gives with the arguments `args` carries.
fn ask(scene: &mut Scene, func: i32, owner: u128, args: SceneArgs) -> SceneAnswer {
    dispatch(scene, &call(func, owner, args))
}

/// The float a range call answers, and the panic a non-float answer leaves.
fn range_of(scene: &mut Scene, func: i32, owner: u128, args: SceneArgs) -> f32 {
    match ask(scene, func, owner, args) {
        SceneAnswer::Value(SceneValue::Float(value)) => value,
        other => panic!("a range call answered {other:?}"),
    }
}

/// The vector a stand-target call answers.
fn vector_of(scene: &mut Scene, func: i32, owner: u128, args: SceneArgs) -> [f32; 3] {
    match ask(scene, func, owner, args) {
        SceneAnswer::Value(SceneValue::Vector(value)) => value,
        other => panic!("a stand-target call answered {other:?}"),
    }
}

/// `osSetSitActiveRange` over the part `owner` names.
fn set_range(scene: &mut Scene, owner: u128, value: f32) {
    assert!(
        matches!(
            ask(scene, SCENE_SET_SIT_ACTIVE_RANGE, owner, with_float(value)),
            SceneAnswer::Value(SceneValue::Void)
        ),
        "osSetSitActiveRange did not answer the pin's nothing"
    );
}

/// `osSetStandTarget` over the part `owner` names.
fn set_stand(scene: &mut Scene, owner: u128, value: [f32; 3]) {
    assert!(
        matches!(
            ask(scene, SCENE_SET_STAND_TARGET, owner, with_vector(value)),
            SceneAnswer::Value(SceneValue::Void)
        ),
        "osSetStandTarget did not answer the pin's nothing"
    );
}

/// `osGetSitActiveRange` over `owner`, the host read of the two fields the
/// writers store.
fn host_range(scene: &mut Scene, owner: u128) -> f32 {
    range_of(
        scene,
        SCENE_GET_SIT_ACTIVE_RANGE,
        owner,
        SceneArgs::default(),
    )
}

/// `osGetStandTarget` over `owner`.
fn host_stand(scene: &mut Scene, owner: u128) -> [f32; 3] {
    vector_of(scene, SCENE_GET_STAND_TARGET, owner, SceneArgs::default())
}

/// Whether the presence is seated on an object, the observable
/// `ScenePresence.IsSitting` gives and the sit cases below read.
fn seated(scene: &Scene) -> bool {
    scene.presences[&agent()]
        .body
        .sitting_on()
        .is_some_and(|seat| seat.part != Uuid::nil())
}

/// One sit attempt at the part `part` names, through the door the NPC module's
/// `Sit` reaches.
fn sit(scene: &mut Scene, part: u128) {
    scene.handle_agent_request_sit(agent(), id(part));
}

/// One stand, through the door the NPC module's `Stand` reaches.
fn stand(scene: &mut Scene) {
    scene.stand_up_presence(agent());
}

#[test]
fn the_four_host_reads_answer_the_field_or_the_pins_default_before_any_write() {
    // A part no writer touched: `Vector3.Zero` and `Quaternion.Identity` for the
    // two sit-target reads (`LSLSystemAPI.cs` 11930, 11933, over the field
    // initialisers at `SceneObjectPart.cs` 370-371) and `0f` and `Vector3.Zero`
    // for the two this row writes (14162, 14173).
    let mut scene = lone_scene();
    assert_eq!(
        vector_of(
            &mut scene,
            SCENE_GET_SIT_TARGET_POS,
            LONE_ID,
            SceneArgs::default()
        ),
        [0.0, 0.0, 0.5],
        "osGetSitTargetPos did not answer the rig's own sit target"
    );
    assert_eq!(
        match ask(
            &mut scene,
            SCENE_GET_SIT_TARGET_ROT,
            LONE_ID,
            SceneArgs::default()
        ) {
            SceneAnswer::Value(SceneValue::Rotation(value)) => value,
            other => panic!("osGetSitTargetRot answered {other:?}"),
        },
        [0.0, 0.0, 0.0, 1.0],
        "osGetSitTargetRot did not answer the identity a part no writer touched carries"
    );
    assert_eq!(host_range(&mut scene, LONE_ID), 0.0, "osGetSitActiveRange");
    assert_eq!(
        host_stand(&mut scene, LONE_ID),
        [0.0; 3],
        "osGetStandTarget"
    );

    // The row's "each on the root and on a child", over both ends of a linkset:
    // the child reads its own part and not the root's, so a write to one and not
    // to the other is visible here and not only in a comment.
    let mut linkset = linkset_scene();
    for owner in [ROOT_ID, CHILD_ID] {
        assert_eq!(
            vector_of(
                &mut linkset,
                SCENE_GET_SIT_TARGET_POS,
                owner,
                SceneArgs::default()
            ),
            [0.0, 0.0, 0.5],
            "osGetSitTargetPos at {owner:#x}"
        );
        assert_eq!(
            host_range(&mut linkset, owner),
            0.0,
            "the range at {owner:#x}"
        );
        assert_eq!(
            host_stand(&mut linkset, owner),
            [0.0; 3],
            "the stand at {owner:#x}"
        );
    }
    set_range(&mut linkset, ROOT_ID, 7.5);
    assert_eq!(
        host_range(&mut linkset, ROOT_ID),
        7.5,
        "the root's own write"
    );
    assert_eq!(
        host_range(&mut linkset, CHILD_ID),
        0.0,
        "the child read the root"
    );
    set_stand(&mut linkset, CHILD_ID, [1.0, 2.0, 3.0]);
    assert_eq!(host_stand(&mut linkset, CHILD_ID), [1.0, 2.0, 3.0]);
    assert_eq!(
        host_stand(&mut linkset, ROOT_ID),
        [0.0; 3],
        "the root read the child"
    );

    // A part with no sit target answers the nil vector and the identity, which is
    // `SceneObjectPart.cs` 371's undeclared figure and 370's initializer. The rig
    // sets a target on every part so the sit cases have one, so the untargeted
    // half of this case is the group the XML read below builds and not a second
    // rig: `blank_part`'s own defaults are the two figures.
    let bare = crate::xml::blank_part();
    assert_eq!(
        bare.sit_target_position, [0.0; 3],
        "the nil vector is not the default"
    );
    assert_eq!(
        bare.sit_target_rotation,
        [0.0, 0.0, 0.0, 1.0],
        "the identity is not the default"
    );
    assert!(!bare.sit_target_active, "a blank part carries a sit target");
}

#[test]
fn os_set_sit_active_range_caps_only_above_and_stores_everything_below_it() {
    // 12843-12848: `if (v > 128f) v = 128f;`, then the comparison and the mark.
    // The cap is an upper bound and the only one, so everything at or below 128
    // stores as it arrives — including the three figures .NET's `>` refuses to
    // compare as greater: a negative, a NaN and a negative infinity. A positive
    // infinity is greater and is capped, which is the asymmetry the recording
    // carries.
    for (given, stored) in [
        (4.0, 4.0),
        (128.0, 128.0),
        (128.000_1, 128.0),
        (200.0, 128.0),
        (1e30, 128.0),
        (f32::INFINITY, 128.0),
        (0.0, 0.0),
        (-0.0, -0.0),
        (-3.0, -3.0),
        (-1e30, -1e30),
        (f32::NEG_INFINITY, f32::NEG_INFINITY),
    ] {
        let mut scene = lone_scene();
        set_range(&mut scene, LONE_ID, given);
        let got = host_range(&mut scene, LONE_ID);
        assert_eq!(
            got.to_bits(),
            stored.to_bits(),
            "osSetSitActiveRange({given}) stored {got:?} and not the pin's {stored:?}"
        );
    }
    // NaN: `NaN > 128.0` is false here as it is on the pin, so the cap does not
    // run and the NaN stores. The getter hands it back unclamped (14162), and the
    // sit it hands to 3489-3498 is taken — `NaN < 0.0` is false so the range leg
    // passes, and `NaN > epsilon` is false so no distance test runs at all.
    let mut scene = with_stander(lone_scene(), RIG_AT);
    set_range(&mut scene, LONE_ID, f32::NAN);
    assert!(
        host_range(&mut scene, LONE_ID).is_nan(),
        "osSetSitActiveRange(NaN) did not store the NaN"
    );
    sit(&mut scene, LONE_ID);
    assert!(
        seated(&scene),
        "a NaN range refused the sit the pin's two comparisons admit"
    );

    // The mark the pin runs is the comparison's, and it is this arm's own: the
    // field is not in the object's update block, so a write that lands the figure
    // it already holds lands no CRC step and pushes no property. What is
    // observable at this level is that the second write changes nothing the store
    // can report, which is the arm's `changed` flag and not a difference in the
    // stored value; the group mark itself is
    // [`StoredScene::stamp_changed`](crate::stored_scene::StoredScene::stamp_changed)'s
    // and Q480d's three camera writes carry the same shape.
    let mut scene = lone_scene();
    set_range(&mut scene, LONE_ID, 5.0);
    set_range(&mut scene, LONE_ID, 5.0);
    assert_eq!(host_range(&mut scene, LONE_ID), 5.0);
}

#[test]
fn os_set_stand_target_stores_what_it_is_given_and_no_bound_runs() {
    // 12862-12868: `if (m_host == null) return;`, then the write and only then
    // `if (!old.ApproxEquals(v) && ...) HasGroupChanged = true;`. The write runs
    // whatever the comparison says, so a vector within the pin's tolerance of the
    // current one still stores and leaves the mark alone; this row's arm compares
    // the components exactly and [docs/found/Q542.md](../../../../../docs/found/Q542.md)
    // records the gap.
    // No bound runs, as the pin runs none, so the three non-finite figures land as
    // they do in Q480d's two camera offsets.
    for given in [
        [1.0, 2.0, 3.0],
        [0.0, 0.0, 0.0],
        [-0.0, -0.0, -0.0],
        [1e30, -1e30, 0.0],
        [f32::INFINITY, f32::NEG_INFINITY, 0.0],
        [f32::NAN, 0.0, f32::NAN],
    ] {
        let mut scene = lone_scene();
        set_stand(&mut scene, LONE_ID, given);
        let got = host_stand(&mut scene, LONE_ID);
        // Bits and not `==`, and not a NaN-aware predicate either: the last case
        // carries a NaN in two of the three components, `f32::NAN == f32::NAN` is
        // false, and a figure that came back as the figure given would fail an
        // equality assertion. Bits are the stronger comparison and not a way
        // round it, because nothing between the call and the read does arithmetic
        // on the offset — the writer assigns the array it was handed and the
        // getter returns the stored one — so a stored figure is the figure given
        // down to its sign bit, and the `-0.0` case in the list is the one that
        // says so. A NaN that came back as something else, or a `-0.0` that came
        // back as `0.0`, fails here as it would not under `==`.
        assert_eq!(
            got.map(f32::to_bits),
            given.map(f32::to_bits),
            "osSetStandTarget({given:?}) stored {got:?} and not the figure it was given"
        );
    }
    // The nil vector is the rig's default and also the figure the stand pose tests
    // for, so writing it back is a write the pose cannot see: 3362's
    // group-relative branch and 3390's part-relative one are chosen by
    // `StandOffset == Vector3.Zero` and not by whether a writer ran.
    let mut scene = lone_scene();
    set_stand(&mut scene, LONE_ID, [0.5, 0.0, 0.0]);
    set_stand(&mut scene, LONE_ID, [0.0; 3]);
    assert_eq!(host_stand(&mut scene, LONE_ID), [0.0; 3]);
}

#[test]
fn the_link_writers_reach_every_part_the_link_number_selects() {
    // `osSetLinkSitActiveRange` (12851-12859) takes `GetLinkParts` and not
    // `OsslSingleLinkPart`, so the three set-shaped selectors reach its loop and
    // write every part they choose: `LINK_SET` both, `LINK_ALL_OTHERS` every part
    // but the host's and `LINK_ALL_CHILDREN` every part but the root's. The script
    // is aboard the root throughout, so the two that name a part relative to the
    // host resolve against the root.
    // `&[u128]` and not an array literal per row: `LINK_SET` selects two prims and
    // the other six one, and one array literal cannot hold both sizes.
    let cases: [(i32, &[u128]); 7] = [
        (LINK_ROOT, &[ROOT_ID]),
        (0, &[ROOT_ID]),
        (LINK_THIS, &[ROOT_ID]),
        (2, &[CHILD_ID]),
        (LINK_SET, &[ROOT_ID, CHILD_ID]),
        (LINK_ALL_OTHERS, &[CHILD_ID]),
        (LINK_ALL_CHILDREN, &[CHILD_ID]),
    ];
    for (link, touched) in cases {
        let mut scene = linkset_scene();
        assert!(
            matches!(
                ask(
                    &mut scene,
                    SCENE_SET_LINK_SIT_ACTIVE_RANGE,
                    ROOT_ID,
                    link_range_call(link, 7.5)
                ),
                SceneAnswer::Value(SceneValue::Void)
            ),
            "osSetLinkSitActiveRange did not answer the pin's nothing"
        );
        for owner in [ROOT_ID, CHILD_ID] {
            let want = if touched.contains(&owner) { 7.5 } else { 0.0 };
            let got = host_range(&mut scene, owner);
            assert_eq!(got, want, "link {link} wrote the part at {owner:#x}");
        }
    }
    // The two numbers that select nothing: one past the last prim, which
    // `GetLinkParts`' guard at 7072-7077 refuses, and an unknown negative one,
    // whose branch answers empty. Both run the write loop zero times, which is the
    // pin's silence and not a refusal.
    for link in [3, 99, -5] {
        let mut scene = linkset_scene();
        ask(
            &mut scene,
            SCENE_SET_LINK_SIT_ACTIVE_RANGE,
            ROOT_ID,
            link_range_call(link, 7.5),
        );
        assert_eq!(
            host_range(&mut scene, ROOT_ID),
            0.0,
            "link {link} wrote the root"
        );
        assert_eq!(
            host_range(&mut scene, CHILD_ID),
            0.0,
            "link {link} wrote the child"
        );
    }
    // A lone part is not groupless: `LINK_SET` over it writes the one part, and
    // `LINK_ALL_CHILDREN` over it writes nothing, the root being excluded.
    for (link, want) in [(LINK_SET, 6.25), (LINK_ALL_CHILDREN, 0.0)] {
        let mut lone = lone_scene();
        ask(
            &mut lone,
            SCENE_SET_LINK_SIT_ACTIVE_RANGE,
            LONE_ID,
            link_range_call(link, 6.25),
        );
        assert_eq!(
            host_range(&mut lone, LONE_ID),
            want,
            "link {link} over a lone part"
        );
    }

    // `osSetLinkStandTarget` (12871-12879) takes `OsslSingleLinkPart` instead,
    // which refuses the three set-shaped selectors at 12599-12604 and answers the
    // first part of the rest. So the same numbers split differently here, and the
    // three refusals write nothing at all.
    for (link, touched) in [
        (LINK_ROOT, [ROOT_ID]),
        (0, [ROOT_ID]),
        (LINK_THIS, [ROOT_ID]),
        (2, [CHILD_ID]),
    ] {
        let mut scene = linkset_scene();
        ask(
            &mut scene,
            SCENE_SET_LINK_STAND_TARGET,
            ROOT_ID,
            link_stand_call(link, [1.0, 0.0, 0.0]),
        );
        for owner in [ROOT_ID, CHILD_ID] {
            let want = if touched.contains(&owner) {
                [1.0, 0.0, 0.0]
            } else {
                [0.0; 3]
            };
            assert_eq!(
                host_stand(&mut scene, owner),
                want,
                "link {link} at {owner:#x}"
            );
        }
    }
    for link in [LINK_SET, LINK_ALL_OTHERS, LINK_ALL_CHILDREN, 3, -5] {
        let mut scene = linkset_scene();
        ask(
            &mut scene,
            SCENE_SET_LINK_STAND_TARGET,
            ROOT_ID,
            link_stand_call(link, [1.0, 0.0, 0.0]),
        );
        assert_eq!(
            host_stand(&mut scene, ROOT_ID),
            [0.0; 3],
            "link {link} wrote the root"
        );
        assert_eq!(
            host_stand(&mut scene, CHILD_ID),
            [0.0; 3],
            "link {link} wrote the child"
        );
    }
    // The script aboard the child, so the two selectors that name a part relative
    // to the host turn with the host: `LINK_THIS` is the child's and
    // `LINK_ALL_OTHERS` over the group is the root's.
    let mut scene = linkset_scene();
    ask(
        &mut scene,
        SCENE_SET_LINK_STAND_TARGET,
        CHILD_ID,
        link_stand_call(LINK_THIS, [0.0, 1.0, 0.0]),
    );
    assert_eq!(
        host_stand(&mut scene, CHILD_ID),
        [0.0, 1.0, 0.0],
        "LINK_THIS from the child"
    );
    assert_eq!(
        host_stand(&mut scene, ROOT_ID),
        [0.0; 3],
        "LINK_THIS from the child wrote the root"
    );
    let mut scene = linkset_scene();
    ask(
        &mut scene,
        SCENE_SET_LINK_SIT_ACTIVE_RANGE,
        CHILD_ID,
        link_range_call(LINK_ALL_OTHERS, 9.5),
    );
    assert_eq!(
        host_range(&mut scene, ROOT_ID),
        9.5,
        "LINK_ALL_OTHERS from the child"
    );
    assert_eq!(
        host_range(&mut scene, CHILD_ID),
        0.0,
        "LINK_ALL_OTHERS wrote its own part"
    );
}

#[test]
fn the_two_link_reads_split_the_gone_host_from_the_unknown_link_number() {
    // `osGetLinkSitActiveRange` (14165-14170) keeps its two misses apart: `0f`
    // for a host with no group and `int.MinValue` widened into a float for a link
    // number that selects nothing. The two must not be "fixed" into agreement, so
    // both are asserted here and [docs/found/Q542.md](../../../../../docs/found/Q542.md)
    // records why.
    let mut scene = linkset_scene();
    set_range(&mut scene, ROOT_ID, 7.5);
    ask(
        &mut scene,
        SCENE_SET_LINK_SIT_ACTIVE_RANGE,
        ROOT_ID,
        link_range_call(2, 9.25),
    );
    for (link, want) in [(LINK_ROOT, 7.5), (LINK_THIS, 7.5), (0, 7.5), (2, 9.25)] {
        assert_eq!(
            range_of(
                &mut scene,
                SCENE_GET_LINK_SIT_ACTIVE_RANGE,
                ROOT_ID,
                with_int(link)
            ),
            want,
            "link {link} did not resolve to the part it names"
        );
    }
    // The three set-shaped selectors and the two numbers that select nothing all
    // answer the sentinel: `OsslSingleLinkPart` refuses the first three before it
    // looks, and `GetLinkParts` answers empty for the last two. `0` is not among
    // them — it resolves to the root, whose range is 7.5.
    for link in [LINK_SET, LINK_ALL_OTHERS, LINK_ALL_CHILDREN, 3, -5] {
        assert_eq!(
            range_of(
                &mut scene,
                SCENE_GET_LINK_SIT_ACTIVE_RANGE,
                ROOT_ID,
                with_int(link)
            ),
            LINK_RANGE_SENTINEL,
            "link {link} did not answer the sentinel"
        );
    }
    // `osGetLinkStandTarget` (14176-14180) answers `Vector3.Zero` for all three
    // of them, so a script cannot tell "no part here" from "no stand target set"
    // on this call while it can on the one above.
    let mut scene = linkset_scene();
    ask(
        &mut scene,
        SCENE_SET_LINK_STAND_TARGET,
        ROOT_ID,
        link_stand_call(2, [1.0, 2.0, 3.0]),
    );
    assert_eq!(
        vector_of(
            &mut scene,
            SCENE_GET_LINK_STAND_TARGET,
            ROOT_ID,
            with_int(2)
        ),
        [1.0, 2.0, 3.0],
        "link 2 read the child's stand target"
    );
    for link in [
        LINK_ROOT,
        0,
        LINK_THIS,
        LINK_SET,
        LINK_ALL_OTHERS,
        LINK_ALL_CHILDREN,
        3,
        -5,
    ] {
        assert_eq!(
            vector_of(
                &mut scene,
                SCENE_GET_LINK_STAND_TARGET,
                ROOT_ID,
                with_int(link)
            ),
            [0.0; 3],
            "link {link} did not answer the nil vector"
        );
    }

    // The gone host. `osGetLinkSitActiveRange`'s `0f` leg is `m_host?.ParentGroup
    // == null` and runs before the link test, so a part the store no longer holds
    // answers `0f` and not the sentinel; `osGetLinkStandTarget` answers the nil
    // vector for the same reason. The four writes answer the pin's `return` and
    // store nothing, and a local owner that names no part takes the same legs,
    // since [`Scene::scene_owner_local`] answers `None` for both.
    let mut scene = linkset_scene();
    assert_eq!(
        dispatch(
            &mut scene,
            &call(SCENE_GET_LINK_SIT_ACTIVE_RANGE, GONE_ID, with_int(2))
        ),
        SceneAnswer::Value(SceneValue::Float(0.0)),
        "a gone host did not answer 0f"
    );
    // The link number is carried because the LSL call always carries one and an
    // argument list with no integer is a shape no script can raise: the handler's
    // own guard answers `Failed` for it, and that is the malformed-internal-call
    // leg beside the row's and not part of it. The pin reads the host before it
    // reads the number (`LSLSystemAPI.cs` 14176-14180: `if (m_host?.ParentGroup
    // == null) return Vector3.Zero;` then `OsslSingleLinkPart(linkNumber)?`), so
    // the answer is the nil vector for any number and the sibling above carries
    // the same `2` for the same reason.
    assert_eq!(
        dispatch(
            &mut scene,
            &call(SCENE_GET_LINK_STAND_TARGET, GONE_ID, with_int(2))
        ),
        SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
        "a gone host did not answer the nil vector"
    );
    for (func, args) in [
        (SCENE_SET_SIT_ACTIVE_RANGE, with_float(7.5)),
        (
            SCENE_SET_LINK_SIT_ACTIVE_RANGE,
            link_range_call(LINK_SET, 7.5),
        ),
        (SCENE_SET_STAND_TARGET, with_vector([1.0, 2.0, 3.0])),
        (
            SCENE_SET_LINK_STAND_TARGET,
            link_stand_call(LINK_SET, [1.0, 2.0, 3.0]),
        ),
    ] {
        assert_eq!(
            dispatch(&mut scene, &call(func, GONE_ID, args)),
            SceneAnswer::Value(SceneValue::Void),
            "a gone host did not answer the pin's nothing for {func}"
        );
    }
    assert_eq!(
        host_range(&mut scene, ROOT_ID),
        0.0,
        "a gone host wrote the root"
    );
    assert_eq!(
        host_stand(&mut scene, ROOT_ID),
        [0.0; 3],
        "a gone host wrote the root"
    );
    // A local owner naming a part the store does not hold, which is the other half
    // of [`Scene::scene_owner_local`]'s `None`.
    let mut scene = linkset_scene();
    let absent = SceneOwner::Local(u64::from(u32::MAX));
    assert_eq!(
        dispatch(
            &mut scene,
            &SceneCall {
                owner: absent,
                ..call(SCENE_GET_SIT_ACTIVE_RANGE, ROOT_ID, SceneArgs::default())
            }
        ),
        SceneAnswer::Value(SceneValue::Float(0.0)),
        "a local owner that names no part did not answer 0f"
    );
}

#[test]
fn a_sit_just_inside_and_just_outside_the_range() {
    // `ScenePresence.cs` 3489-3498, the two legs the row's contract names. The
    // range the script wrote is the one the sit reads: the write lands through
    // [`ScriptFieldEdit::SitActiveRange`] into the layer the store holds live and
    // `sit_facts` reads it back, so the call below and the getter above are one
    // figure and not two.
    let mut scene = with_stander(lone_scene(), INSIDE);
    set_range(&mut scene, LONE_ID, RANGE);
    assert_eq!(host_range(&mut scene, LONE_ID), RANGE);
    sit(&mut scene, LONE_ID);
    assert!(seated(&scene), "a sit 3 m from a 4 m range was refused");

    // 5 m out, and the same rig with the same range: refused, with nothing written
    // to the presence.
    let mut scene = with_stander(lone_scene(), OUTSIDE);
    set_range(&mut scene, LONE_ID, RANGE);
    sit(&mut scene, LONE_ID);
    assert!(!seated(&scene), "a sit 5 m from a 4 m range was taken");

    // Exactly on the bound: 3498's `>` is strict, so a distance of the range
    // itself is inside it. Both sides of the comparison are the same product, so
    // this is not a tolerance case.
    let mut scene = with_stander(lone_scene(), ON_THE_BOUND);
    set_range(&mut scene, LONE_ID, RANGE);
    sit(&mut scene, LONE_ID);
    assert!(seated(&scene), "a sit exactly on the range was refused");

    // A range of zero takes no distance test at all — 3498's guard is
    // `> SIT_RANGE_EPSILON` — so 5 m sits and 50 m would too. This is the default
    // a part no writer touched carries, and it is why the getter case above and
    // this one agree on `0.0`.
    let mut scene = with_stander(lone_scene(), OUTSIDE);
    sit(&mut scene, LONE_ID);
    assert!(seated(&scene), "a zero range bounded the sit");

    // A negative range refuses at 3491, before the distance leg, so it refuses
    // from inside it as it does from outside. `osSetSitActiveRange` stores it
    // without a bound, so a script can hand the sit decision a range that refuses
    // every sit; that is the pin's behaviour and not a gap in the port.
    for range in [-3.0, f32::NEG_INFINITY] {
        let mut scene = with_stander(lone_scene(), INSIDE);
        set_range(&mut scene, LONE_ID, range);
        sit(&mut scene, LONE_ID);
        assert!(
            !seated(&scene),
            "a range of {range} took a sit from inside it"
        );
    }
    // The cap is observable in a sit and not only in a getter: `1e30` stores as
    // 128, so a sit 100 m out is taken and one 200 m out is refused, where the
    // figure it was given would have taken both.
    for (distance, seats) in [(100.0, true), (200.0, false)] {
        let far = [RIG_AT[0] + distance, RIG_AT[1], RIG_AT[2]];
        let mut scene = with_stander(lone_scene(), far);
        set_range(&mut scene, LONE_ID, 1e30);
        assert_eq!(
            host_range(&mut scene, LONE_ID),
            128.0,
            "the cap did not land"
        );
        sit(&mut scene, LONE_ID);
        assert_eq!(
            seated(&scene),
            seats,
            "a {distance} m sit against a capped range"
        );
    }

    // The range a link number wrote is the range the sit reads, so the two forms
    // of the writer are one door and not two. The seat is the child, whose world
    // position is two metres along x from the root's, and the stander is 5 m from
    // the child and 7 m from the root: a range of 4 refuses and a range of 0 takes
    // it, and neither answer belongs to the root's own range.
    let stander = [RIG_AT[0] + CHILD_OFFSET[0] + 5.0, RIG_AT[1], RIG_AT[2]];
    let mut scene = with_stander(linkset_scene(), stander);
    ask(
        &mut scene,
        SCENE_SET_LINK_SIT_ACTIVE_RANGE,
        ROOT_ID,
        link_range_call(2, RANGE),
    );
    sit(&mut scene, CHILD_ID);
    assert!(
        !seated(&scene),
        "the range a link number wrote did not reach the sit"
    );
    ask(
        &mut scene,
        SCENE_SET_LINK_SIT_ACTIVE_RANGE,
        ROOT_ID,
        link_range_call(2, 0.0),
    );
    sit(&mut scene, CHILD_ID);
    assert!(
        seated(&scene),
        "a range of 0 written by the link form refused the sit"
    );
}

#[test]
fn a_stand_with_and_without_a_target() {
    // `ScenePresence.cs` 3362 and 3390-3392 choose the stand pose by
    // `StandOffset == Vector3.Zero`, and the stand offset is the field this row's
    // two writers store. With no target written the pose is the group-relative one
    // 3362 forms; with one, 3390 replaces it with the part's own world position
    // turned by the offset. The two figures themselves are Q199b's and
    // `fixtures/sit-pose/poses.txt` records them; what this proves is that the pose
    // the frame answers moves when the script writes the field, which is this row's
    // claim and not the pose formula's.
    let mut scene = with_stander(lone_scene(), RIG_AT);
    sit(&mut scene, LONE_ID);
    assert!(seated(&scene), "the rig did not seat");
    let without = scene
        .stand_pose_for(agent())
        .expect("the seated presence has a stand pose");
    set_stand(&mut scene, LONE_ID, [0.0, 0.0, 1.0]);
    assert_eq!(host_stand(&mut scene, LONE_ID), [0.0, 0.0, 1.0]);
    let with = scene
        .stand_pose_for(agent())
        .expect("the seated presence has a stand pose");
    assert_ne!(
        without.position, with.position,
        "the stand pose ignored the stand target the script wrote"
    );
    // Writing the nil vector back puts the pose on the other branch again, which
    // is the read the stand route makes and not a cache of the first answer.
    set_stand(&mut scene, LONE_ID, [0.0; 3]);
    let again = scene
        .stand_pose_for(agent())
        .expect("the seated presence has a stand pose");
    assert_eq!(
        again.position, without.position,
        "clearing the stand target did not put the pose back"
    );

    // The stand the presence actually takes, through the door the NPC module's
    // `Stand` reaches: the pose above is what `stand_up_presence` writes.
    set_stand(&mut scene, LONE_ID, [0.0, 0.0, 1.0]);
    stand(&mut scene);
    assert!(!seated(&scene), "the stand left the presence seated");
    assert_eq!(
        scene.presences[&agent()].pose.position,
        with.position,
        "the stand did not write the pose the seat's facts answer"
    );

    // The link form, over a linkset whose seat is the child: the offset written on
    // link 2 is the one the child's stand reads, and the root's stays nil.
    let mut scene = with_stander(linkset_scene(), INSIDE);
    sit(&mut scene, CHILD_ID);
    assert!(seated(&scene), "the child seat did not take the sit");
    let before = scene.stand_pose_for(agent()).expect("the seated presence");
    ask(
        &mut scene,
        SCENE_SET_LINK_STAND_TARGET,
        CHILD_ID,
        link_stand_call(LINK_THIS, [0.0, 0.0, 2.0]),
    );
    assert_eq!(
        vector_of(
            &mut scene,
            SCENE_GET_LINK_STAND_TARGET,
            CHILD_ID,
            with_int(LINK_THIS)
        ),
        [0.0, 0.0, 2.0],
        "the link form did not store on the child"
    );
    let after = scene.stand_pose_for(agent()).expect("the seated presence");
    assert_ne!(
        before.position, after.position,
        "the child's stand ignored its target"
    );
    assert_eq!(
        host_stand(&mut scene, ROOT_ID),
        [0.0; 3],
        "the child's write reached the root"
    );
}

#[test]
fn a_change_while_somebody_is_seated_reaches_the_next_sit_and_the_stand() {
    // The row's last point. A write while a presence holds the seat changes
    // nothing the sit already took — the pose, the occupancy and the seat's camera
    // controls are the pin's at 3519-3558 and no writer here touches them — and it
    // is read by everything that runs after: the next sit's range test and the
    // stand's offset.
    let mut scene = with_stander(lone_scene(), RIG_AT);
    sit(&mut scene, LONE_ID);
    assert!(seated(&scene), "the rig did not seat");
    let held = scene.presences[&agent()]
        .body
        .sitting_on()
        .expect("the seat")
        .part;
    assert_eq!(held, id(LONE_ID), "the presence seated on another part");

    set_range(&mut scene, LONE_ID, -1.0);
    set_stand(&mut scene, LONE_ID, [0.0, 0.0, 1.0]);
    assert!(seated(&scene), "a write while seated stood the presence up");
    assert_eq!(
        scene.presences[&agent()]
            .body
            .sitting_on()
            .expect("the seat")
            .part,
        held,
        "a write while seated moved the seat"
    );
    assert_eq!(host_range(&mut scene, LONE_ID), -1.0);
    assert_eq!(host_stand(&mut scene, LONE_ID), [0.0, 0.0, 1.0]);
    // The occupancy the sit recorded is still the presence's, so a second script
    // on the same part finds the seat taken and not free.
    assert!(
        scene.sit_claim_active(id(LONE_ID)),
        "a write while seated dropped the occupancy"
    );

    // Standing up now takes the offset written while the presence was seated.
    let pose = scene.stand_pose_for(agent()).expect("the seated presence");
    stand(&mut scene);
    assert!(!seated(&scene));
    assert_eq!(scene.presences[&agent()].pose.position, pose.position);

    // The range written while seated is the next sit's range test: from 5 m out a
    // range of -1 refuses at 3491, and a range of 0 takes no distance test and
    // seats.
    scene
        .presences
        .get_mut(&agent())
        .expect("the presence")
        .pose
        .position = OUTSIDE;
    sit(&mut scene, LONE_ID);
    assert!(!seated(&scene), "a range of -1 took a sit from 5 m out");
    set_range(&mut scene, LONE_ID, 0.0);
    sit(&mut scene, LONE_ID);
    assert!(
        seated(&scene),
        "a range of 0 refused a sit it takes no test of"
    );
}

#[test]
fn the_saved_object_carries_both_written_fields() {
    // The row's "whether the change is saved with the object". Neither field is in
    // the object's update block, so neither write pushes properties; what carries
    // them to the database is the part's own row, and the two columns are
    // `standtargetx/y/z` and `sitactrange` (`objects.rs` 1049-1050's read and its
    // writer's). The object's XML is the same two figures in the archive form, so
    // a write, a save and a read back is one round trip over the pair and proves
    // the writer and the reader agree on them.
    //
    // The C# read-back the dispatch names is not this test: the script oracle
    // starts no region and holds no persistence, and the row says "No live check",
    // so the read is recorded as pending in
    // [docs/found/Q542.md](../../../../../docs/found/Q542.md) and not claimed here.
    let mut scene = linkset_scene();
    set_range(&mut scene, ROOT_ID, 7.5);
    set_stand(&mut scene, ROOT_ID, [1.0, -2.0, 3.5]);
    ask(
        &mut scene,
        SCENE_SET_LINK_SIT_ACTIVE_RANGE,
        ROOT_ID,
        link_range_call(2, 128.0),
    );
    ask(
        &mut scene,
        SCENE_SET_LINK_STAND_TARGET,
        ROOT_ID,
        link_stand_call(2, [0.0, 0.5, -0.25]),
    );

    let root = scene
        .objects
        .local_id_of_uuid(id(ROOT_ID))
        .expect("the root is stored");
    let (_, parts) = scene.objects.group_parts(root).expect("the linkset");
    assert_eq!(parts.len(), 2, "the saved group lost a part");
    let group = rig_group(parts.iter().map(|part| part.as_ref().clone()).collect());
    let written = crate::xml::to_xml2(&group);
    let back = crate::xml::from_xml2(&written).expect("the written object does not read back");
    assert_eq!(back.parts.len(), 2, "the read-back group lost a part");
    for (part, expected_range, expected_stand) in [
        (&back.parts[0], 7.5_f32, [1.0_f32, -2.0, 3.5]),
        (&back.parts[1], 128.0, [0.0_f32, 0.5, -0.25]),
    ] {
        assert_eq!(
            part.sit_active_range.to_bits(),
            expected_range.to_bits(),
            "the saved range of link {} did not survive",
            part.link_num
        );
        assert_eq!(
            part.stand_offset, expected_stand,
            "the saved stand offset of link {} did not survive",
            part.link_num
        );
    }
    // The two sit-target fields Q479 owns travel the same way and this row does
    // not change them, so the round trip carries the rig's own figures and not
    // figures a write here invented.
    for part in &back.parts {
        assert_eq!(
            part.sit_target_position,
            [0.0, 0.0, 0.5],
            "the sit target moved"
        );
        assert_eq!(
            part.sit_target_rotation,
            [0.0, 0.0, 0.0, 1.0],
            "the sit rotation moved"
        );
        assert!(part.sit_target_active, "the sit-target bit did not survive");
    }

    // The lone prim, which is the shape the recording's `lone` and `switch-off`
    // sections run over and not a two-part group with one part removed: the
    // writer emits a parts list and the reader takes its length from that list,
    // so a group of one round-trips on its own terms. The figures are the two
    // host writers' and no assertion above could be satisfied by them, and the
    // link writers add nothing here because on a lone prim every link number
    // selects the same part.
    let mut lone = lone_scene();
    set_range(&mut lone, LONE_ID, 3.25);
    set_stand(&mut lone, LONE_ID, [-4.5, 0.125, 6.0]);
    let lone_root = lone
        .objects
        .local_id_of_uuid(id(LONE_ID))
        .expect("the lone part is stored");
    let (_, lone_parts) = lone.objects.group_parts(lone_root).expect("the lone group");
    assert_eq!(lone_parts.len(), 1, "the lone group grew a part");
    let lone_group = rig_group(
        lone_parts
            .iter()
            .map(|part| part.as_ref().clone())
            .collect(),
    );
    let lone_written = crate::xml::to_xml2(&lone_group);
    let lone_back =
        crate::xml::from_xml2(&lone_written).expect("the lone object does not read back");
    assert_eq!(
        lone_back.parts.len(),
        1,
        "the read-back lone group lost its part"
    );
    let lone_part = &lone_back.parts[0];
    assert_eq!(
        lone_part.sit_active_range.to_bits(),
        3.25_f32.to_bits(),
        "the lone part's saved range did not survive"
    );
    assert_eq!(
        lone_part.stand_offset,
        [-4.5_f32, 0.125, 6.0],
        "the lone part's saved stand offset did not survive"
    );
    assert_eq!(lone_part.uuid, id(LONE_ID), "the lone uuid did not survive");
    // The lone part comes back at link number 0 and not at the `LINK_ROOT` the
    // rig gave it, and that is the pin's figure and not a loss: a single-part
    // group's root is zero because it is not a linkset, `SceneObjectGroup.cs`
    // 4754-4758 ("Single prim left", and again at 4576-4579 when an unlink
    // leaves one behind) with its own comment at 4394, and linking a second prim
    // turns that zero back into a one at 4397-4398. Ferroan's reader enforces
    // the same invariant in `finish_parts` (`xml_read.rs` 282), which overwrites
    // the root's number from the part count whatever the file said. The
    // assertion is here because the round trip is where the two agree in the
    // open, and because 1 is what a reader of this file would guess.
    assert_eq!(
        lone_part.link_num, 0,
        "the lone part's link number is not the pin's zero for a single prim"
    );
    assert_eq!(
        lone_part.sit_target_position,
        [0.0, 0.0, 0.5],
        "the lone sit target moved"
    );
    assert_eq!(
        lone_part.sit_target_rotation,
        [0.0, 0.0, 0.0, 1.0],
        "the lone sit rotation moved"
    );
    assert!(
        lone_part.sit_target_active,
        "the lone sit-target bit did not survive"
    );
}
