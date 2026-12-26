// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q464's seven force calls (P4.G8.1) on the frame's own request channel:
//! `llSetForce` (46400), `llGetForce` (46401), `llSetTorque` (46402),
//! `llGetTorque` (46403), `llSetForceAndTorque` (46404), `llApplyImpulse`
//! (46405) and `llApplyRotationalImpulse` (46406), driven through
//! `Request::ScriptScene`, the entry the bridge's part owner serves (D39),
//! against stored parts admitted by [`TerrainFrame::with_objects`].
//!
//! What each case witnesses and why its expectation is the one it is:
//!
//! - The **guards the seven do not share**. `llSetForce` has a wearer branch and
//!   `llSetTorque` has none (`LSLSystemAPI.cs` 2271-2275 against 2295-2307),
//!   `llApplyImpulse`'s flag test excepts a worn group and
//!   `llApplyRotationalImpulse`'s does not (2325 against 2341), only
//!   `llApplyImpulse` tests a finite vector and caps one (2328-2330), and only
//!   the two impulses reach the part's `inTransit` test (2231, 2300). The pin's
//!   order is the handlers' order and these cases pin it call by call.
//! - The **three cases the dispatch names**. A prim that is not physical stores
//!   nothing and answers zero; a child prim writes and answers the root's pair
//!   and carries none of its own; and the pair outlives the physics flag both
//!   ways, because the pin's two reads test the host and nothing else (2142,
//!   2291-2292) while its two writes test the flag (2276, 2300).
//! - The **turn**, as the pin's own operator makes it. `force *=
//!   m_host.GetWorldRotation()` (2279) is the calling part's absolute rotation
//!   over the stored vector, and `rotate_vec` transcribes the pin's
//!   `operator*(Vector3, Quaternion)` (`Vector3.cs` 1557-1583) bit for bit.
//!   Every turn expectation here is a 180° turn about Z, `[0, 0, 1, 0]`, whose
//!   matrix form (`obb.rs` 294-298 with `x = y = 0`, `z = 1`, `w = 0`) is
//!   `1 - 0 - 2 = -1` on the two diagonal cells and `1` on the third, so it
//!   negates X and Y and leaves Z alone with no rounding anywhere: the expected
//!   vector is the input's own three components with two signs changed, and not
//!   a value taken back out of the function under test.
//! - The **impulse arithmetic**, as the pin's comparison makes it. The cap
//!   compares the squared length against `20000f * 20000f` and renormalizes past
//!   it (2329-2330), so the boundary is strict and a vector at exactly the cap
//!   is left alone; and the angular impulse has neither test (2336-2345), so a
//!   non-finite torque reaches the forward unchanged. Every capped vector below
//!   lands on its expectation exactly in `f32`, which was checked before writing
//!   it: the square roots of `20001²`, `40000²`, `80000²` and of the 3-4-5
//!   pair's `50000²` are the axis values and `50000` themselves, `1 × 20000` is
//!   the cap, and `30000/50000` and `40000/50000` times the cap round to `12000`
//!   and `16000`. Those five expectations are the pin's arithmetic and not a
//!   measurement of ours.
//!
//! The forwards themselves are read back through
//! [`StoredScene::script_force_forwards`], the test-only record of what each
//! handler decided to send to the worker. That record exists because four of the
//! seven store nothing observable when the frame has no worker to ask: the two
//! impulses store nothing on the part at all, and the pin's `PhysActor` is a
//! field of the part that is there once the group is physical while Ferroan's
//! worker is a handle the frame may not hold. The record is the handler's
//! *decision*, made either way, so a case here witnesses the decision and not a
//! packet on the worker.
//!
//! The pin's bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 2141-2142
//! and 2259-2345, over `SceneObjectPart.cs` 1760-1804, 2229-2238, 2298-2307,
//! 2760-2765 and 3809-3832, `SceneObjectGroup.cs` 3626-3655 and `JoltPrim.cs`
//! 1840-1902 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

use super::*;
use crate::stored_scene::{ForceForward, ForceSeam};
use ferroan_scripting::{SceneArgs, SessionId};
use std::time::Duration;

/// The longest the frame's answer is waited for.
const FORCE_WAIT: Duration = Duration::from_secs(30);

/// `PrimFlags.Physics` (`prim_flags.rs` 62), the bit the pin tests at
/// `LSLSystemAPI.cs` 2276, 2300, 2325 and 2341.
const FORCE_PHYSICS: u32 = 1;

/// The recorded root, child and item of the tests, distinct from every other
/// set's. The band is the row's own (46400-46499), as its binding ids are.
const FORCE_PART: u128 = 0x4640_0001;
const FORCE_CHILD: u128 = 0x4640_0002;
const FORCE_ITEM: u128 = 0x4640_0011;
/// A part the region never admitted, for the null-host cases.
const FORCE_GONE: u128 = 0x4640_0099;
/// The owner every part carries (Program.cs `Owner`).
const FORCE_OWNER: u128 = 0x2222;

/// `20000f`, the speed `llApplyImpulse` renormalizes an impulse down to
/// (`LSLSystemAPI.cs` 2329-2330). Spelled out here and not imported from the
/// handler, so the arithmetic a case asserts is the arithmetic the pin's line
/// reads and a change to the handler's constant cannot move an expectation with
/// it.
const CAP: f32 = 20000.0;

/// A 180° turn about Z: `x = y = 0`, `z = 1`, `w = 0`, whose matrix form is
/// exact on every component (see the module note).
const HALF_TURN_Z: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// The identity, `blank_part`'s own default, spelled out so a case that means
/// "no turn" does not depend on what the default happens to be.
const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn force_part(uuid: u128, flags: u32) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = Uuid::from_u128(FORCE_OWNER);
    part.flags = flags;
    part.group_position = [128.0, 128.0, 25.0];
    let mut script = crate::xml::blank_item(1);
    script.item_id = Uuid::from_u128(FORCE_ITEM);
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    part.items.push(script);
    part
}

/// One admitted group holding the parts under the test's ids, physical or not as
/// the case names.
fn force_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
    )
    .expect("the frame starts")
}

/// A single-part frame with the part under the root's id.
fn solo(flags: u32) -> TerrainFrame {
    force_frame(vec![force_part(FORCE_PART, flags)])
}

/// A root and a child, the child at `parent_id` 1 as `attachment_save`'s fixture
/// links two, each carrying the rotation the turn cases read.
fn linkset(root_rotation: [f32; 4], child_rotation: [f32; 4]) -> TerrainFrame {
    let mut root = force_part(FORCE_PART, FORCE_PHYSICS);
    root.rotation = root_rotation;
    let mut child = force_part(FORCE_CHILD, FORCE_PHYSICS);
    child.parent_id = 1;
    child.rotation = child_rotation;
    force_frame(vec![root, child])
}

/// The local id the store gave one of the test's parts.
fn local_of(frame: &TerrainFrame, part: u128) -> u32 {
    frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(part))
        .unwrap_or_else(|| panic!("the part {part:#x} was not admitted"))
}

/// The group root's local id, which is the key the stored pair is under.
fn root_of(frame: &TerrainFrame, part: u128) -> u32 {
    frame
        .objects
        .root_local(local_of(frame, part))
        .expect("every admitted part belongs to a root")
}

/// One scene call against the recorded part and item.
fn force_call(func: i32, args: SceneArgs) -> SceneCall {
    force_call_on(FORCE_PART, func, args)
}

/// The same call addressed to another part, which is how the child cases reach
/// the group through a member.
fn force_call_on(part: u128, func: i32, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::from_u128(FORCE_ITEM)),
        owner: SceneOwner::Part(Uuid::from_u128(part)),
        item: Some(Uuid::from_u128(FORCE_ITEM)),
        args,
    }
}

/// The answer the frame's loop gave, the way the bridge's part owner takes it.
fn force_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(FORCE_WAIT)
        .expect("the frame did not answer")
}

/// `llSetForce`, `llSetTorque` and the two impulses share one `args=vi`: the
/// vector and the local flag.
fn vector_and_flag(value: [f32; 3], local: bool) -> SceneArgs {
    SceneArgs {
        vectors: vec![value],
        ints: vec![i32::from(local)],
        ..SceneArgs::default()
    }
}

/// `llSetForceAndTorque`'s `args=vvi`: two vectors and the one flag both read.
fn both_vectors(first: [f32; 3], second: [f32; 3], local: bool) -> SceneArgs {
    SceneArgs {
        vectors: vec![first, second],
        ints: vec![i32::from(local)],
        ..SceneArgs::default()
    }
}

/// The answer every one of the five writes gives: the pin's `void`, which the
/// bridge carries as a zero-element `LLSD` list.
fn assert_void(answer: SceneAnswer, what: &str) {
    match answer {
        SceneAnswer::Value(SceneValue::Void) => {}
        other => panic!("{what} answers the pin's void, got {other:?}"),
    }
}

/// The vector one of the two reads answers, and nothing else.
fn assert_vector(answer: SceneAnswer, want: [f32; 3], what: &str) {
    match answer {
        SceneAnswer::Value(SceneValue::Vector(vector)) => {
            assert_eq!(vector, want, "{what} answers the stored field")
        }
        other => panic!("{what} answers a vector, got {other:?}"),
    }
}

/// The force the store holds under the root of one of the test's parts.
fn stored_force(frame: &TerrainFrame, part: u128) -> [f32; 3] {
    frame.objects.root_script_force(local_of(frame, part))
}

/// The torque the store holds under the root of one of the test's parts.
fn stored_torque(frame: &TerrainFrame, part: u128) -> [f32; 3] {
    frame.objects.root_script_torque(local_of(frame, part))
}

/// The two reads on a root that stores nothing, so the cases above read as the
/// five writes they are about.
fn assert_both_reads_zero(frame: &TerrainFrame) {
    assert_vector(
        force_answer(frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [0.0; 3],
        "llGetForce",
    );
    assert_vector(
        force_answer(frame, force_call(SCENE_GET_TORQUE, SceneArgs::default())),
        [0.0; 3],
        "llGetTorque",
    );
}

/// A root that is not physical stores nothing on any of the five writes and
/// answers zero on both reads: `LSLSystemAPI.cs` 2276, 2300, 2325 and 2341
/// refuse the store, and 2142 and 2291-2292 answer the field, which was never
/// written. The two reads carry no flag test, so the zero they answer is the zero
/// of a field and not a refusal of its own.
#[test]
fn a_non_physical_root_stores_nothing_and_answers_zero() {
    let frame = solo(0);

    for (name, func, args) in [
        (
            "llSetForce",
            SCENE_SET_FORCE,
            vector_and_flag([3.0, 4.0, 5.0], false),
        ),
        (
            "llSetTorque",
            SCENE_SET_TORQUE,
            vector_and_flag([1.0, 2.0, 3.0], false),
        ),
        (
            "llSetForceAndTorque",
            SCENE_SET_FORCE_AND_TORQUE,
            both_vectors([3.0, 4.0, 5.0], [1.0, 2.0, 3.0], false),
        ),
        (
            "llApplyImpulse",
            SCENE_APPLY_IMPULSE,
            vector_and_flag([3.0, 4.0, 5.0], false),
        ),
        (
            "llApplyRotationalImpulse",
            SCENE_APPLY_ROTATIONAL_IMPULSE,
            vector_and_flag([1.0, 2.0, 3.0], false),
        ),
    ] {
        assert_void(
            force_answer(&frame, force_call(func, args)),
            &format!("{name} on a root without the physics flag"),
        );
    }

    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "a root without the physics flag reaches no actor, on any of the five"
    );
    assert_both_reads_zero(&frame);
}

/// A physical root stores the pair on the two setters and answers it on the two
/// reads, and neither impulse stores anything: `SceneObjectGroup.applyImpulse`
/// 3635-3640 hands an impulse to the actor and keeps no field.
#[test]
fn a_physical_root_stores_the_pair_and_both_reads_answer_it() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);

    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([1.0, -2.0, 3.5], false)),
        ),
        "llSetTorque",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_IMPULSE,
                vector_and_flag([30.0, 40.0, 0.0], false),
            ),
        ),
        "llApplyImpulse",
    );

    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [3.0, 4.0, 5.0],
        "the region-axes vector is stored as given, with the flag false"
    );
    assert_eq!(
        stored_torque(&frame, FORCE_PART),
        [1.0, -2.0, 3.5],
        "the torque is stored beside it, on the same root"
    );
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![
            ForceForward::Force {
                root,
                force: [3.0, 4.0, 5.0],
                local: false,
            },
            ForceForward::Torque {
                root,
                torque: [1.0, -2.0, 3.5],
                local: false,
            },
            ForceForward::Impulse {
                root,
                force: [30.0, 40.0, 0.0],
            },
        ],
        "the three writes forward in call order, and the impulse under the pin's \
         own `false` at SceneObjectGroup.cs 3639"
    );

    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [3.0, 4.0, 5.0],
        "llGetForce",
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_TORQUE, SceneArgs::default())),
        [1.0, -2.0, 3.5],
        "llGetTorque",
    );
    assert_eq!(
        frame.objects.script_force_forwards().len(),
        3,
        "neither read reaches the actor"
    );
}

/// `llSetForceAndTorque` is the two calls and nothing else
/// (`LSLSystemAPI.cs` 2311-2312), so one call stores both halves and forwards
/// twice, force first — the order the pin's body reads and the one a worn group's
/// asymmetry would make observable.
#[test]
fn ll_set_force_and_torque_stores_both_halves_from_one_call() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);

    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_SET_FORCE_AND_TORQUE,
                both_vectors([3.0, 4.0, 5.0], [1.0, 2.0, 3.0], false),
            ),
        ),
        "llSetForceAndTorque",
    );

    assert_eq!(stored_force(&frame, FORCE_PART), [3.0, 4.0, 5.0]);
    assert_eq!(stored_torque(&frame, FORCE_PART), [1.0, 2.0, 3.0]);
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![
            ForceForward::Force {
                root,
                force: [3.0, 4.0, 5.0],
                local: false,
            },
            ForceForward::Torque {
                root,
                torque: [1.0, 2.0, 3.0],
                local: false,
            },
        ],
        "the force is stored and forwarded before the torque, as 2311-2312 order them"
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [3.0, 4.0, 5.0],
        "llGetForce",
    );
}

/// The pair outlives the physics flag both ways. The pin's two writes test the
/// flag (2276, 2300) and its two reads do not (2142, 2291-2292), so a root that
/// stops being physical keeps answering what it stored while it was, and a root
/// that becomes one starts answering the field it was left with. The toggle goes
/// through `apply_flag_edit`, the path the owner's viewer packet takes, and not
/// through a hand-written part, so the flag change is the store's own.
#[test]
fn the_pair_outlives_the_physics_flag_either_way() {
    let frame = solo(0);
    let root = root_of(&frame, FORCE_PART);

    // Not physical: the write refuses and nothing is stored.
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce on a root without the physics flag",
    );
    assert_eq!(stored_force(&frame, FORCE_PART), [0.0; 3]);

    // Becomes physical. The field is still zero, so the read answers zero and
    // the write now stores.
    let effect = frame.objects.apply_flag_edit(&crate::PrimFlagEdit::Flags {
        local_id: root,
        use_physics: true,
        temporary: false,
        phantom: false,
        extra: None,
    });
    assert!(effect.stored, "the toggle is stored: {effect:?}");
    assert_eq!(
        frame.objects.root_uses_physics(root),
        Some(true),
        "the root reads physical"
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [0.0; 3],
        "llGetForce before any write on the physical root",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce on the root that became physical",
    );
    assert_eq!(stored_force(&frame, FORCE_PART), [3.0, 4.0, 5.0]);

    // Stops being physical. The write refuses from here on and the read keeps
    // answering the stored vector, which is the pin's own answer: 2291-2292 test
    // the host and nothing else.
    frame.objects.apply_flag_edit(&crate::PrimFlagEdit::Flags {
        local_id: root,
        use_physics: false,
        temporary: false,
        phantom: false,
        extra: None,
    });
    assert_eq!(
        frame.objects.root_uses_physics(root),
        Some(false),
        "the root reads non-physical again"
    );
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([9.0, 9.0, 9.0], false)),
        ),
        "llSetTorque on the root that stopped being physical",
    );
    assert_eq!(
        stored_torque(&frame, FORCE_PART),
        [0.0; 3],
        "the refused torque is not stored"
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [3.0, 4.0, 5.0],
        "llGetForce on the root that stopped being physical",
    );
}

/// The pin's actor test: `PhysicsActor pa = RootPart.PhysActor; if (pa == null)
/// return;` (2277-2278, and the same at 2301-2302 for the torque) — a call
/// whose prim is not in the physics scene stores nothing and answers void even
/// with the physics flag set. Ferroan's actor lives on the worker, so the frame
/// asks it per call: the wear below retires the root's body through the sync (a
/// worn group's parts make none, Q571c), and the write that follows answers the
/// pin's `void` with nothing stored, nothing forwarded and no seam taken.
/// Lifting the wear without marking anything leaves the body retired — the
/// registry is the scene's own and the worker's answer does not follow it — and
/// the next edit puts the body back, after which the same write stores.
#[test]
fn a_write_to_a_root_with_no_placed_body_stores_nothing() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);
    frame.objects.set_attachment(root, 4);
    assert!(
        frame.objects.set_text(root, None, Some("worn".to_owned())),
        "the description edit stamps the root"
    );
    // The answer's own hand-off runs the sync that reads the wear: the parts
    // make no bodies and the placed one is removed before the answer.
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [0.0; 3],
        "llGetForce on the root whose body the wear retired",
    );
    // The wear lifts without a mark, so the body stays retired.
    frame.objects.clear_attachment(root);
    assert!(!frame.objects.is_attachment(root), "the wear is lifted");
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce on a physical root the worker holds no body for",
    );
    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [0.0; 3],
        "the write to a root with no placed body stores nothing"
    );
    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "the refused write forwards nothing"
    );
    assert!(
        frame.objects.script_force_seams().is_empty(),
        "the refused write takes no seam"
    );
    // An edit puts the body back, and the same write now stores: the flag was
    // never the whole question, and the question is asked per call.
    assert!(
        frame
            .objects
            .set_text(root, None, Some("worn again".to_owned())),
        "the second description edit stamps the root"
    );
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce on the root whose body the edit restored",
    );
    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [3.0, 4.0, 5.0],
        "the write to the root with a placed body stores"
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [3.0, 4.0, 5.0],
        "llGetForce answers the stored pair",
    );
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![ForceForward::Force {
            root,
            force: [3.0, 4.0, 5.0],
            local: false,
        }],
        "the stored write forwards once"
    );
    assert_eq!(
        frame.objects.script_force_seams(),
        vec![ForceSeam::Took],
        "the seam took the force on the body the worker holds"
    );
}

/// The pin's two impulse paths stop on the group's `pa is not null` guard --
/// `SceneObjectGroup.applyImpulse` 3635-3636 for the linear impulse and
/// `ApplyAngularImpulse` 3646-3649 for the angular one, the actor test ahead of
/// its `!IsAttachment` -- so an impulse on a root the worker holds no body for is
/// dropped in silence and never reaches the seam to answer `Err(NativeError::Body)`
/// and log where the pin logs nothing. The two setters were given the same gate
/// (`a_write_to_a_root_with_no_placed_body_stores_nothing`); the impulses carry it
/// at the pin's position. This retires a *non-attachment* root's body the way
/// wear-and-lift does, so the actor gate alone stops both impulses -- the
/// attachment test that catches the worn case's linear impulse
/// (`a_worn_group_takes_the_force_branch_and_stores_nothing`) has nothing to
/// catch on a root that is not worn -- then sends both and reads the decision
/// record: nothing forwarded, no seam taken. An edit puts the body back and the
/// same impulse forwards, so the gate is asked per call.
#[test]
fn an_impulse_on_a_root_with_no_placed_body_reaches_no_worker() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);
    // The wear retires the body through the sync, and the lift leaves it retired:
    // the registry is the scene's own and the worker's answer does not follow it.
    frame.objects.set_attachment(root, 4);
    assert!(
        frame.objects.set_text(root, None, Some("worn".to_owned())),
        "the description edit stamps the root"
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [0.0; 3],
        "llGetForce on the root whose body the wear retired",
    );
    frame.objects.clear_attachment(root);
    assert!(!frame.objects.is_attachment(root), "the wear is lifted");

    // Both impulses on the body-less root answer the pin's void and forward
    // nothing: the actor gate stops them where the pin's `pa is not null` does.
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_IMPULSE,
                vector_and_flag([30.0, 40.0, 0.0], false),
            ),
        ),
        "llApplyImpulse on a physical root the worker holds no body for",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_ROTATIONAL_IMPULSE,
                vector_and_flag([1.0, 2.0, 3.0], false),
            ),
        ),
        "llApplyRotationalImpulse on a physical root the worker holds no body for",
    );
    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "neither impulse reaches the worker: the actor gate stops them"
    );
    assert!(
        frame.objects.script_force_seams().is_empty(),
        "neither impulse takes a seam"
    );

    // An edit puts the body back, and the same impulse now forwards: the gate is
    // asked per call and is not latched by the earlier refusal.
    assert!(
        frame
            .objects
            .set_text(root, None, Some("worn again".to_owned())),
        "the second description edit stamps the root"
    );
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_IMPULSE,
                vector_and_flag([30.0, 40.0, 0.0], false),
            ),
        ),
        "llApplyImpulse on the root whose body the edit restored",
    );
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![ForceForward::Impulse {
            root,
            force: [30.0, 40.0, 0.0],
        }],
        "the restored body lets the impulse forward"
    );
}

/// A child prim writes and answers the root's pair and carries none of its own.
/// Both of the pin's writes root-forward before storing (`SceneObjectPart.cs`
/// 3811-3814, 3825-3828) and both of its reads root-forward in the getter
/// (1764-1767, 1787-1790), so the child's address is the group's, the store holds
/// one entry under the root, and the child's own `m_force` is never written and
/// never read.
#[test]
fn a_child_prim_writes_and_answers_the_root_and_carries_no_pair_of_its_own() {
    let frame = linkset(IDENTITY, IDENTITY);
    let root = root_of(&frame, FORCE_PART);
    let child = local_of(&frame, FORCE_CHILD);
    assert_ne!(root, child, "the two parts resolved to two local ids");
    assert_eq!(
        root_of(&frame, FORCE_CHILD),
        root,
        "the child's group root is the root the test addressed"
    );

    assert_void(
        force_answer(
            &frame,
            force_call_on(
                FORCE_CHILD,
                SCENE_SET_FORCE,
                vector_and_flag([3.0, 4.0, 5.0], false),
            ),
        ),
        "llSetForce from the child",
    );
    assert_void(
        force_answer(
            &frame,
            force_call_on(
                FORCE_CHILD,
                SCENE_SET_TORQUE,
                vector_and_flag([1.0, 2.0, 3.0], false),
            ),
        ),
        "llSetTorque from the child",
    );

    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![
            ForceForward::Force {
                root,
                force: [3.0, 4.0, 5.0],
                local: false,
            },
            ForceForward::Torque {
                root,
                torque: [1.0, 2.0, 3.0],
                local: false,
            },
        ],
        "both forwards name the root and not the child that made them"
    );
    // The child's own address answers the same entry, which is the root-forward
    // in the getter and the store's `root_local` resolution agreeing.
    assert_eq!(
        stored_force(&frame, FORCE_CHILD),
        [3.0, 4.0, 5.0],
        "the child reads the root's field"
    );
    assert_vector(
        force_answer(
            &frame,
            force_call_on(FORCE_CHILD, SCENE_GET_FORCE, SceneArgs::default()),
        ),
        [3.0, 4.0, 5.0],
        "llGetForce from the child",
    );
    assert_vector(
        force_answer(
            &frame,
            force_call_on(FORCE_CHILD, SCENE_GET_TORQUE, SceneArgs::default()),
        ),
        [1.0, 2.0, 3.0],
        "llGetTorque from the child",
    );
    assert_eq!(
        frame.objects.script_force_forwards().len(),
        2,
        "neither read reaches the actor"
    );
}

/// A local force is turned by the **calling part's** absolute rotation before it
/// is stored on the root (`LSLSystemAPI.cs` 2279 over `GetWorldRotation`
/// 2760-2765), and the root stores the turned vector (3816). Each expectation is
/// the exact matrix form of the 180° turn about Z, so no component is taken back
/// out of `rotate_vec`.
#[test]
fn a_local_force_is_turned_by_the_calling_part_rotation() {
    // The turn on the root: `GetWorldRotation` answers the part's own
    // `RotationOffset` for a root (2764).
    let frame = linkset(HALF_TURN_Z, IDENTITY);
    let root = root_of(&frame, FORCE_PART);
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], true)),
        ),
        "llSetForce local on the root",
    );
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![ForceForward::Force {
            root,
            force: [-3.0, -4.0, 5.0],
            local: true,
        }],
        "the forwarded vector is the input turned by 180° about Z, and the flag \
         rides along unturned, as the pin's `SetScriptForce(force, local)` takes it"
    );
    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [-3.0, -4.0, 5.0],
        "the root stores the turned vector"
    );

    // The turn on a member: `GetWorldRotation` answers the root's rotation times
    // the member's own (2764). With the root at the identity the product is the
    // child's rotation exactly, so the child's call turns by the same quaternion
    // and stores on the same root.
    let frame = linkset(IDENTITY, HALF_TURN_Z);
    let root = root_of(&frame, FORCE_PART);
    assert_void(
        force_answer(
            &frame,
            force_call_on(
                FORCE_CHILD,
                SCENE_SET_TORQUE,
                vector_and_flag([3.0, 4.0, 5.0], true),
            ),
        ),
        "llSetTorque local from the child",
    );
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![ForceForward::Torque {
            root,
            torque: [-3.0, -4.0, 5.0],
            local: true,
        }],
        "the member turns by the root's rotation times its own, and stores on the root"
    );
    assert_eq!(stored_torque(&frame, FORCE_PART), [-3.0, -4.0, 5.0]);

    // A region-axes vector is stored as given: the turn is behind `if (local !=
    // 0)` at 2279 and 2303, so a false flag leaves the vector alone whatever the
    // rotation is. The root here is the turned one, so the same numbers that came
    // back negated above must come back as given.
    let frame = linkset(HALF_TURN_Z, IDENTITY);
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetTorque region-axes on the turned root",
    );
    assert_eq!(
        stored_torque(&frame, FORCE_PART),
        [3.0, 4.0, 5.0],
        "a region-axes torque is stored unturned"
    );
}

/// A zero write retires the entry, and the read then answers the zero the pin's
/// field holds. The pin stores the zero and answers it (3816, 1765); Ferroan's
/// overlay drops the entry when both halves are zero, and the two agree on the
/// answer, which is what makes the drop invisible. The one-half-zero case is the
/// pin's own forced-set rule: `on` is the pair no longer both being zero
/// (`JoltPrim.cs` 1884).
#[test]
fn a_zero_write_retires_the_entry_and_the_read_answers_zero() {
    let frame = solo(FORCE_PHYSICS);

    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce",
    );
    assert_eq!(stored_force(&frame, FORCE_PART), [3.0, 4.0, 5.0]);
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([1.0, 2.0, 3.0], false)),
        ),
        "llSetTorque",
    );

    // Both halves held, one goes to zero: the entry survives and the other half
    // is untouched.
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([0.0; 3], false)),
        ),
        "llSetForce zero with a torque stored",
    );
    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [0.0; 3],
        "the zero replaced the stored vector"
    );
    assert_eq!(
        stored_torque(&frame, FORCE_PART),
        [1.0, 2.0, 3.0],
        "the torque survived the force being cleared"
    );
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [0.0; 3],
        "llGetForce with the force cleared",
    );

    // Both halves zero: the entry retires, and the reads answer the same zeros
    // they would have answered from a stored entry.
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([0.0; 3], false)),
        ),
        "llSetTorque zero with the force already zero",
    );
    assert_both_reads_zero(&frame);
}

/// A non-finite impulse is dropped and an impulse past the cap is renormalized
/// (`LSLSystemAPI.cs` 2328-2330). The finite test runs first and the pin's own
/// comment at 2326-2327 says why: the cap's comparison lets a NaN through, since
/// `NaN > x` is false, and turns an infinity into a NaN, since `inf / inf` is
/// one. Neither reports, so neither records a forward and neither stores.
#[test]
fn a_non_finite_impulse_is_dropped_and_an_over_cap_one_is_renormalized() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);

    for (name, force) in [
        ("a NaN x", [f32::NAN, 4.0, 5.0]),
        ("an infinite y", [3.0, f32::INFINITY, 5.0]),
        ("a negative infinite z", [3.0, 4.0, f32::NEG_INFINITY]),
    ] {
        assert_void(
            force_answer(
                &frame,
                force_call(SCENE_APPLY_IMPULSE, vector_and_flag(force, false)),
            ),
            &format!("llApplyImpulse with {name}"),
        );
    }
    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "a non-finite impulse reaches no actor and is counted nowhere, as 2328 drops it"
    );

    // The cap's boundary is strict — the squared length must exceed
    // `20000f * 20000f` — so a vector at exactly the cap is left alone.
    for (name, force, want) in [
        ("at the cap", [CAP, 0.0, 0.0], [CAP, 0.0, 0.0]),
        ("just over the cap", [CAP + 1.0, 0.0, 0.0], [CAP, 0.0, 0.0]),
        ("at twice the cap", [CAP * 2.0, 0.0, 0.0], [CAP, 0.0, 0.0]),
        (
            "at four times the cap",
            [CAP * 4.0, 0.0, 0.0],
            [CAP, 0.0, 0.0],
        ),
        (
            "at three times the cap along 3-4-5",
            [CAP * 1.5, CAP * 2.0, 0.0],
            [12000.0, 16000.0, 0.0],
        ),
    ] {
        assert_void(
            force_answer(
                &frame,
                force_call(SCENE_APPLY_IMPULSE, vector_and_flag(force, false)),
            ),
            &format!("llApplyImpulse {name}"),
        );
        let forwards = frame.objects.script_force_forwards();
        assert_eq!(
            forwards.last(),
            Some(&ForceForward::Impulse { root, force: want }),
            "llApplyImpulse {name} renormalizes to the cap"
        );
    }

    assert_eq!(
        frame.objects.script_force_forwards().len(),
        5,
        "the five finite impulses forward once each and the three non-finite ones not at all"
    );
    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [0.0; 3],
        "an impulse stores nothing on the part, as 3635-3640 hands it to the actor"
    );
}

/// The angular forwards, compared bitwise and not with the derived `PartialEq`.
///
/// `ForceForward`'s `PartialEq` is float equality, and a NaN torque is not equal
/// to itself, so a whole-vector `assert_eq!` over a list holding one reports two
/// identical-looking vectors as different and says nothing about which component
/// moved. Bitwise comparison is also the stronger claim the pin's body makes:
/// 2336-2345 hand the argument to the group's method untouched, so every bit of
/// every component must arrive as it went in, and a turn or a clamp that changed
/// a bit would go red here where `==` could pass on a NaN payload swap.
fn assert_angular_forwards(got: &[ForceForward], want: &[(u32, [f32; 3])], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: one forward per call");
    for (forward, (root, torque)) in got.iter().zip(want) {
        match forward {
            ForceForward::AngularImpulse {
                root: forwarded_root,
                torque: forwarded,
            } => {
                assert_eq!(
                    *forwarded_root, *root,
                    "{what}: the forward names the group root"
                );
                for (component, expected) in forwarded.iter().zip(torque) {
                    assert_eq!(
                        component.to_bits(),
                        expected.to_bits(),
                        "{what}: the torque reaches the forward bit for bit"
                    );
                }
            }
            other => panic!("{what}: expected an angular impulse, got {other:?}"),
        }
    }
}

/// `llApplyRotationalImpulse` has neither the finite test nor the cap
/// (`LSLSystemAPI.cs` 2336-2345 against 2328-2330), so a non-finite torque
/// reaches the forward unchanged and the worker's own guard is what cuts it.
#[test]
fn an_angular_impulse_carries_no_finite_test_and_no_cap() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);

    let huge = [1.0e30, 0.0, 0.0];
    let nan = [f32::NAN, 0.0, 0.0];
    let infinite = [f32::INFINITY, 0.0, 0.0];
    for (name, torque) in [
        ("an uncapped magnitude", huge),
        ("a NaN", nan),
        ("an infinity", infinite),
    ] {
        assert_void(
            force_answer(
                &frame,
                force_call(
                    SCENE_APPLY_ROTATIONAL_IMPULSE,
                    vector_and_flag(torque, false),
                ),
            ),
            &format!("llApplyRotationalImpulse with {name}"),
        );
    }

    assert_angular_forwards(
        &frame.objects.script_force_forwards(),
        &[(root, huge), (root, nan), (root, infinite)],
        "the torque reaches the forward uncapped and untested, as 2336-2345 leave it",
    );
    assert_eq!(
        stored_torque(&frame, FORCE_PART),
        [0.0; 3],
        "an angular impulse stores nothing on the part"
    );
}

/// A worn group stores nothing and forwards nothing on any of the four writes.
/// The pin hands the force to the wearer's presence and returns before the flag
/// is read (`LSLSystemAPI.cs` 2271-2275), so the group stores nothing;
/// Ferroan's group side carries no `AttachedAvatar` (Q571a), so the force
/// branch has no presence to name and answers the pin's `void`. `llSetTorque`
/// has no such branch (2295-2307), but wear retires the group's body — its
/// parts make none — so the torque stops at the missing actor (2301-2302) and
/// stores nothing here for the same reason. `llApplyImpulse`'s flag test
/// excepts a worn group (2325) and its wearer route has no presence to name;
/// `llApplyRotationalImpulse`'s flag test (2341) carries no attachment
/// exception, so a worn physical group passes it and meets the group's actor
/// test (3646) -- not the `!IsAttachment` test nested inside it at 3649 --
/// because the wear retired its body to a null actor. Ferroan's impulse gate
/// asks that actor question ahead of its own attachment test.
/// The wear is `set_attachment`, the registry write the production door makes,
/// plus a description edit standing in for the dirty mark the production wear's
/// seat leaves on the root, so the sync retires the body before the next answer
/// — the order production wear takes. `docs/found/Q464.md` section 4.1 records
/// the route the wearer needs.
#[test]
fn a_worn_group_takes_the_force_branch_and_stores_nothing() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);
    frame.objects.set_attachment(root, 1);
    assert!(
        frame.objects.is_attachment(root),
        "the group reads as an attachment"
    );
    assert!(
        frame.objects.set_text(root, None, Some("worn".to_owned())),
        "the description edit stamps the root"
    );
    // The answer's own hand-off runs the sync that reads the wear: the parts
    // make no bodies and the placed one is removed before the answer.
    assert_vector(
        force_answer(&frame, force_call(SCENE_GET_FORCE, SceneArgs::default())),
        [0.0; 3],
        "llGetForce on the worn group",
    );

    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce on a worn group",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([1.0, 2.0, 3.0], false)),
        ),
        "llSetTorque on a worn group",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_IMPULSE,
                vector_and_flag([30.0, 40.0, 0.0], false),
            ),
        ),
        "llApplyImpulse on a worn group",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_ROTATIONAL_IMPULSE,
                vector_and_flag([1.0, 2.0, 3.0], false),
            ),
        ),
        "llApplyRotationalImpulse on a worn group",
    );

    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "no worn write reaches the worker: the force and the linear impulse take \
         the wearer branch, and the torque and the angular impulse stop at the \
         actor the wear retired"
    );
    assert!(
        frame.objects.script_force_seams().is_empty(),
        "no worn write takes a seam"
    );
    assert_eq!(
        stored_force(&frame, FORCE_PART),
        [0.0; 3],
        "the worn group stores no force"
    );
    assert_eq!(
        stored_torque(&frame, FORCE_PART),
        [0.0; 3],
        "the worn group stores no torque: its actor stopped existing with the wear"
    );
}

/// A group in transit takes neither impulse. The `inTransit` test is the part's
/// own (`SceneObjectPart.cs` 2231, 2300) and the LSL layer never makes it, so it
/// is the one guard the two impulses carry that the two stores do not: a constant
/// force and torque are stored on a crossing group and an impulse is not. The
/// marking goes through `begin_crossing`, the route the region's own crossing
/// takes, and not through a hand-written set.
#[test]
fn a_group_in_transit_takes_neither_impulse() {
    let frame = solo(FORCE_PHYSICS);
    let root = root_of(&frame, FORCE_PART);

    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false)),
        ),
        "llSetForce before the crossing",
    );
    assert!(
        frame.objects.begin_crossing(root).is_some(),
        "an admitted root can begin a crossing"
    );
    assert!(frame.objects.in_transit(root), "the group reads in transit");

    // The two stores are not stopped by it: no store tests `inTransit`.
    assert_void(
        force_answer(
            &frame,
            force_call(SCENE_SET_TORQUE, vector_and_flag([1.0, 2.0, 3.0], false)),
        ),
        "llSetTorque in transit",
    );
    assert_eq!(stored_torque(&frame, FORCE_PART), [1.0, 2.0, 3.0]);

    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_IMPULSE,
                vector_and_flag([30.0, 40.0, 0.0], false),
            ),
        ),
        "llApplyImpulse in transit",
    );
    assert_void(
        force_answer(
            &frame,
            force_call(
                SCENE_APPLY_ROTATIONAL_IMPULSE,
                vector_and_flag([1.0, 2.0, 3.0], false),
            ),
        ),
        "llApplyRotationalImpulse in transit",
    );
    assert_eq!(
        frame.objects.script_force_forwards(),
        vec![
            ForceForward::Force {
                root,
                force: [3.0, 4.0, 5.0],
                local: false,
            },
            ForceForward::Torque {
                root,
                torque: [1.0, 2.0, 3.0],
                local: false,
            },
        ],
        "the two stores are forwarded and the two impulses are dropped by 2231 and 2300"
    );
}

/// A part the store no longer holds answers the pin's null host: both reads give
/// the zero vector and the five writes give the pin's `void`, because
/// `scene_owner_local` resolves no local id for a uuid the region never admitted
/// and the pin's `m_host?.ParentGroup == null` is the same answer (2142, 2291).
///
/// The pin's two reads do **not** test `IsDeleted` while its five writes do, so
/// on a *deleted* group the pin still answers the stored vector and Ferroan
/// answers zero. That divergence is `docs/found/Q464.md` section 4.3's; a group
/// the region never held is not the case it is about, and the two agree here.
#[test]
fn a_part_the_store_no_longer_holds_answers_the_null_host() {
    let frame = solo(FORCE_PHYSICS);

    assert_vector(
        force_answer(
            &frame,
            force_call_on(FORCE_GONE, SCENE_GET_FORCE, SceneArgs::default()),
        ),
        [0.0; 3],
        "llGetForce on a part the region never held",
    );
    assert_vector(
        force_answer(
            &frame,
            force_call_on(FORCE_GONE, SCENE_GET_TORQUE, SceneArgs::default()),
        ),
        [0.0; 3],
        "llGetTorque on a part the region never held",
    );
    for (name, func, args) in [
        (
            "llSetForce",
            SCENE_SET_FORCE,
            vector_and_flag([3.0, 4.0, 5.0], false),
        ),
        (
            "llSetTorque",
            SCENE_SET_TORQUE,
            vector_and_flag([1.0, 2.0, 3.0], false),
        ),
        (
            "llSetForceAndTorque",
            SCENE_SET_FORCE_AND_TORQUE,
            both_vectors([3.0, 4.0, 5.0], [1.0, 2.0, 3.0], false),
        ),
        (
            "llApplyImpulse",
            SCENE_APPLY_IMPULSE,
            vector_and_flag([3.0, 4.0, 5.0], false),
        ),
        (
            "llApplyRotationalImpulse",
            SCENE_APPLY_ROTATIONAL_IMPULSE,
            vector_and_flag([1.0, 2.0, 3.0], false),
        ),
    ] {
        assert_void(
            force_answer(&frame, force_call_on(FORCE_GONE, func, args)),
            &format!("{name} on a part the region never held"),
        );
    }
    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "a part the region never held reaches no actor"
    );
}

/// The five writes' missing arguments: each answers the frame's failure with its own
/// message, and the store and the record stay empty — a call without its arguments ran
/// nothing. These are the shapes the generated bridge's own count check cannot produce,
/// so only a case can reach the eight `Failed` arms. Three of the five handlers test
/// their arguments before they resolve a part, and the two impulses resolve the part and
/// the physics flag first (`scene_forces.rs` 433-441 and 517-524), so every case runs on
/// a physical root: that is the frame the other cases use and the only one that reaches
/// the impulses' arms at all.
#[test]
fn the_five_writes_answer_a_failure_for_missing_arguments() {
    let frame = solo(FORCE_PHYSICS);

    // `llSetForce` and `llSetTorque` read one `args=vi` pair through the same
    // `force_args`, so either half missing is one arm and one message each.
    let mut no_vector = force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false));
    no_vector.args.vectors.clear();
    assert_eq!(
        force_answer(&frame, no_vector),
        SceneAnswer::Failed("llSetForce arrived without its pair".into()),
        "llSetForce without its vector"
    );
    let mut no_flag = force_call(SCENE_SET_FORCE, vector_and_flag([3.0, 4.0, 5.0], false));
    no_flag.args.ints.clear();
    assert_eq!(
        force_answer(&frame, no_flag),
        SceneAnswer::Failed("llSetForce arrived without its pair".into()),
        "llSetForce without its local flag"
    );

    let mut no_torque_vector =
        force_call(SCENE_SET_TORQUE, vector_and_flag([1.0, 2.0, 3.0], false));
    no_torque_vector.args.vectors.clear();
    assert_eq!(
        force_answer(&frame, no_torque_vector),
        SceneAnswer::Failed("llSetTorque arrived without its pair".into()),
        "llSetTorque without its vector"
    );
    let mut no_torque_flag = force_call(SCENE_SET_TORQUE, vector_and_flag([1.0, 2.0, 3.0], false));
    no_torque_flag.args.ints.clear();
    assert_eq!(
        force_answer(&frame, no_torque_flag),
        SceneAnswer::Failed("llSetTorque arrived without its pair".into()),
        "llSetTorque without its local flag"
    );

    // `llSetForceAndTorque` is the pin's two calls in order over one `args=vvi`, and
    // its two tests are separate: the pair of vectors, then the one flag both read.
    let mut no_vectors = force_call(
        SCENE_SET_FORCE_AND_TORQUE,
        both_vectors([3.0, 4.0, 5.0], [1.0, 2.0, 3.0], false),
    );
    no_vectors.args.vectors.clear();
    assert_eq!(
        force_answer(&frame, no_vectors),
        SceneAnswer::Failed("llSetForceAndTorque arrived without its two vectors".into()),
        "llSetForceAndTorque without its vectors"
    );
    let mut no_pair_flag = force_call(
        SCENE_SET_FORCE_AND_TORQUE,
        both_vectors([3.0, 4.0, 5.0], [1.0, 2.0, 3.0], false),
    );
    no_pair_flag.args.ints.clear();
    assert_eq!(
        force_answer(&frame, no_pair_flag),
        SceneAnswer::Failed("llSetForceAndTorque arrived without its local flag".into()),
        "llSetForceAndTorque without its local flag"
    );

    // The two impulses are the pair that resolves first, so these four are the cases
    // that reach them: `llApplyImpulse`'s at 2325's own shape and `llApplyRotational
    // Impulse`'s at 2341's, the angular one's message naming the torque.
    let mut no_impulse = force_call(
        SCENE_APPLY_IMPULSE,
        vector_and_flag([30.0, 40.0, 0.0], false),
    );
    no_impulse.args.vectors.clear();
    assert_eq!(
        force_answer(&frame, no_impulse),
        SceneAnswer::Failed("llApplyImpulse arrived without its force".into()),
        "llApplyImpulse without its force"
    );
    let mut no_impulse_flag = force_call(
        SCENE_APPLY_IMPULSE,
        vector_and_flag([30.0, 40.0, 0.0], false),
    );
    no_impulse_flag.args.ints.clear();
    assert_eq!(
        force_answer(&frame, no_impulse_flag),
        SceneAnswer::Failed("llApplyImpulse arrived without its local flag".into()),
        "llApplyImpulse without its local flag"
    );

    let mut no_angular = force_call(
        SCENE_APPLY_ROTATIONAL_IMPULSE,
        vector_and_flag([1.0, 2.0, 3.0], false),
    );
    no_angular.args.vectors.clear();
    assert_eq!(
        force_answer(&frame, no_angular),
        SceneAnswer::Failed("llApplyRotationalImpulse arrived without its torque".into()),
        "llApplyRotationalImpulse without its torque"
    );
    let mut no_angular_flag = force_call(
        SCENE_APPLY_ROTATIONAL_IMPULSE,
        vector_and_flag([1.0, 2.0, 3.0], false),
    );
    no_angular_flag.args.ints.clear();
    assert_eq!(
        force_answer(&frame, no_angular_flag),
        SceneAnswer::Failed("llApplyRotationalImpulse arrived without its local flag".into()),
        "llApplyRotationalImpulse without its local flag"
    );

    assert_both_reads_zero(&frame);
    assert!(
        frame.objects.script_force_forwards().is_empty(),
        "a call without its arguments reaches no actor"
    );
}
