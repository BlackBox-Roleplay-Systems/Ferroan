// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q466a's frame tests (P4.G8.3a): the six drive calls against a real
//! physics worker, read back on the frame's own state.
//!
//! Every worker test drives a real worker — `Physics::start` on the
//! recording's 1/11 s heartbeat with stepping off, the vehicle replay's
//! worker test's shape — syncs a scene onto it and posts each call the way
//! the bridge posts it: a local owner, the item's session, the frame's
//! worker. What each test then reads back is the frame's half of the row —
//! the stored group fields (`move_state`, `hover_state`, `buoyancy`), the
//! forwarded record (`move_forwarded`, `hover_forwarded`,
//! `buoyancy_forwarded`) and the answer — against the pin's bodies at
//! `LSLSystemAPI.cs` 2350-2429 and `SceneObjectGroup.cs` 3663-3911 at
//! Pin10. The worker's own stores are the physics row's tests; the record
//! here witnesses the handler ran the forward, refusals included, as the
//! float-on-water and inertia records do.
//!
//! The mixed-flag linkset test is the one that tells the guard families
//! apart: the move pair's group methods read the root's actor and the
//! buoyancy body addresses the root directly, while the hover trio's LSL
//! body reads the calling part's actor first — a physical root with a
//! non-physical child caller arms a move and refuses a hover, exactly as
//! the pin's two guards compose.

use super::*;

/// The cull settings every scene here runs with: interest off, so a call's
/// answer is the handler's and not the viewer's.
fn drive_cull() -> crate::culling::CullSettings {
    crate::culling::CullSettings {
        enabled: false,
        interval_ms: 5000.0,
        distance: 32.0,
        region_x: 256,
        region_y: 256,
        viewer_cache: true,
    }
}

/// One one-metre box at the region's middle, a real worker behind it and the
/// scene synced onto that worker, as the vehicle replay's worker test builds.
/// `physical` sets the root's `PrimFlags.Physics` bit — the bit every guard
/// here reads as the pin's `PhysActor` nullness. Returns the worker, the
/// scene and the root's local id.
fn drive(physical: bool) -> (Physics, Scene, u32) {
    let config =
        ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n")
            .unwrap();
    let physics = Physics::start(&config, 1.0 / 11.0).unwrap();
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics.set_scene_terrain(&vec![25.0; cells]).unwrap();
    let owner = Uuid::from_u128(0x4660_A001);
    let mut group = box_group(0x4660_A002, owner, [128.0, 128.0, 40.0]);
    if physical {
        group.parts[0].flags |= 1; // PrimFlags.Physics
    }
    let mut scene = object_scene(vec![group], drive_cull());
    sync_prim_bodies(&physics, &mut scene, true);
    let root = scene.objects.physics_roots()[0];
    (physics, scene, root)
}

/// `llMoveToTarget`'s call in the shape the bridge posts: the target vector
/// and the tau, `args=vf`.
fn move_call(root: u32, target: [f32; 3], tau: f32) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_MOVE_TO_TARGET,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs {
            vectors: vec![target],
            floats: vec![tau],
            ..Default::default()
        },
    }
}

/// `llStopMoveToTarget`'s call: no arguments, `args=`.
fn stop_move_call(root: u32) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_STOP_MOVE_TO_TARGET,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs::default(),
    }
}

/// `llSetBuoyancy`'s call: the value, `args=f`.
fn buoyancy_call(root: u32, value: f32) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_SET_BUOYANCY,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs {
            floats: vec![value],
            ..Default::default()
        },
    }
}

/// `llSetHoverHeight`'s and `llGroundRepel`'s call: the height and the tau
/// in the float slots, the water flag in the integer slot, `args=fif`.
fn hover_call(func: i32, root: u32, height: f32, water: i32, tau: f32) -> SceneCall {
    SceneCall {
        func,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs {
            ints: vec![water],
            floats: vec![height, tau],
            ..Default::default()
        },
    }
}

/// `llStopHover`'s call: no arguments, `args=`.
fn stop_hover_call(root: u32) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_STOP_HOVER,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs::default(),
    }
}

/// The arm's witness: a positive tau remembers the group's three fields and
/// forwards the request, the pin's `m_scriptMove*` remember (3683-3685) and
/// the actor write (3689-3691) in one step.
#[test]
fn move_to_target_remembers_the_group_fields_and_forwards_the_arm() {
    let (physics, mut scene, root) = drive(true);
    let target = [130.0, 128.0, 40.0];
    let call = move_call(root, target, 1.5);
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void),
        "the pin's body answers the binding's void"
    );
    assert_eq!(
        scene.objects.move_state(root),
        Some(MoveState {
            active: true,
            target,
            tau: 1.5,
        }),
        "the group's remembered fields"
    );
    assert_eq!(
        scene.move_forwarded,
        vec![(root, MoveWrite::Arm { target, tau: 1.5 })],
        "the forward the handler ran"
    );
}

/// The silent-fail rule (`SceneObjectGroup.cs` 3665-3667): a tau of 0 or
/// less does nothing and leaves an earlier target as it is, and NaN fails
/// the gate too — `tau > 0` being false for it — so all three answer the
/// void with nothing stored and nothing forwarded.
#[test]
fn move_to_target_silently_fails_a_tau_that_is_not_positive() {
    let (physics, mut scene, root) = drive(true);
    for tau in [0.0f32, -1.0, f32::NAN] {
        let call = move_call(root, [130.0, 128.0, 40.0], tau);
        assert_eq!(
            scene.scene_call(&call, None, Some(&physics)),
            SceneAnswer::Value(SceneValue::Void),
            "tau {tau} answers the pin's silent failure"
        );
    }
    assert_eq!(
        scene.objects.move_state(root),
        None,
        "no tau stored a target"
    );
    assert!(scene.move_forwarded.is_empty(), "no tau forwarded");
}

/// The clamp (`LSLSystemAPI.cs` 2354-2358): a target outside the region has
/// X and Y clamped to `[0, size - 0.01]` and Z never touched. The frame
/// carries no grid client, so — as the region-position row recorded — every
/// outside target clamps here, the neighbouring-region answer having no
/// counterpart to consult.
#[test]
fn move_to_target_clamps_an_outside_target_and_never_touches_z() {
    let (physics, mut scene, root) = drive(true);
    let edge_x = REGION_EDGE[0] - 0.01;
    let edge_y = REGION_EDGE[1] - 0.01;
    // Past the far edge: X and Y clamp, Z stays whatever the script sent.
    let far = move_call(root, [300.0, 300.0, 999.0], 1.0);
    assert_eq!(
        scene.scene_call(&far, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    // Past the near edge: both clamp to zero.
    let near = move_call(root, [-5.0, -5.0, 40.0], 2.0);
    assert_eq!(
        scene.scene_call(&near, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    // Inside: untouched.
    let inside = move_call(root, [130.0, 128.5, 41.0], 3.0);
    assert_eq!(
        scene.scene_call(&inside, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.move_forwarded,
        vec![
            (
                root,
                MoveWrite::Arm {
                    target: [edge_x, edge_y, 999.0],
                    tau: 1.0,
                }
            ),
            (
                root,
                MoveWrite::Arm {
                    target: [0.0, 0.0, 40.0],
                    tau: 2.0
                }
            ),
            (
                root,
                MoveWrite::Arm {
                    target: [130.0, 128.5, 41.0],
                    tau: 3.0,
                }
            ),
        ],
        "the three arms carry the clamped targets"
    );
    assert_eq!(
        scene.objects.move_state(root),
        Some(MoveState {
            active: true,
            target: [130.0, 128.5, 41.0],
            tau: 3.0,
        }),
        "the last arm is what the remember holds"
    );
}

/// A NaN component survives the clamp: .NET's typed `Math.Clamp` and Rust's
/// `f32::clamp` both answer NaN for it — both engines' comparisons against
/// NaN being false, each measured on this host, 24 Dec 2026 — so the
/// remember carries the NaN exactly as the pin's group fields would, and
/// the worker's drive is what refuses it from there.
#[test]
fn move_to_target_keeps_a_nan_target_the_way_the_pin_does() {
    let (physics, mut scene, root) = drive(true);
    let call = move_call(root, [f32::NAN, 128.0, 40.0], 1.0);
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    let state = scene
        .objects
        .move_state(root)
        .expect("the NaN target armed like any other");
    assert!(
        state.target[0].is_nan(),
        "the clamp kept the NaN: {state:?}"
    );
    assert_eq!(state.target[1], 128.0, "the finite components stand");
    assert_eq!(state.target[2], 40.0, "Z was never in the clamp");
    assert!(state.active);
    assert_eq!(state.tau, 1.0);
}

/// The stop (`SceneObjectGroup.cs` 3698-3720): the clear runs before the
/// grabbed check and the actor write, the remembered target and tau stay,
/// the actor's active flag goes false, and the root's terse update rides —
/// "send a stop information" (3718) — through the stored scene's change
/// path, so the dirty record takes the stamp and no viewer byte exists
/// anywhere.
#[test]
fn stop_move_to_target_clears_the_flag_and_rides_the_terse_update() {
    let (physics, mut scene, root) = drive(true);
    let arm = move_call(root, [130.0, 128.0, 40.0], 1.5);
    assert_eq!(
        scene.scene_call(&arm, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    // Drain whatever the arm's path stamped, so the ride below is the
    // stop's own — as the stored scene's terse-ride test drains.
    scene.objects.take_physics_dirty();
    let stop = stop_move_call(root);
    assert_eq!(
        scene.scene_call(&stop, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.take_physics_dirty(),
        vec![root],
        "the stop's terse update stamps the root"
    );
    let state = scene
        .objects
        .move_state(root)
        .expect("the arm's remember survives the stop");
    assert!(!state.active, "the stop cleared the active flag");
    assert_eq!(
        state.target,
        [130.0, 128.0, 40.0],
        "the target stays remembered"
    );
    assert_eq!(state.tau, 1.5, "the tau stays remembered");
    assert_eq!(
        scene.move_forwarded,
        vec![
            (
                root,
                MoveWrite::Arm {
                    target: [130.0, 128.0, 40.0],
                    tau: 1.5
                }
            ),
            (root, MoveWrite::Disarm),
        ],
        "the arm and the stop, in call order"
    );
}

/// The ride runs for any root — the pin's `ScheduleTerseUpdate` at 3718 is
/// outside the actor check — while a root without an actor forwards
/// nothing: the clear and the stamp are the stop's whole behaviour there.
#[test]
fn stop_move_to_target_rides_the_terse_update_without_an_actor() {
    let (physics, mut scene, root) = drive(false);
    scene.objects.take_physics_dirty();
    let stop = stop_move_call(root);
    assert_eq!(
        scene.scene_call(&stop, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.take_physics_dirty(),
        vec![root],
        "the ride runs whatever the root holds"
    );
    assert!(scene.move_forwarded.is_empty(), "no actor, no forward");
    assert_eq!(
        scene.objects.move_state(root),
        None,
        "no arm ran, nothing to clear"
    );
}

/// The buoyancy split: the pin's setter stores `m_buoyancy` on every path
/// that reaches the root (`SceneObjectPart.cs` 1756) and writes the actor
/// only when it holds one (1753-1754). A physical root stores and forwards;
/// a non-physical root stores and sends nothing.
#[test]
fn buoyancy_stores_on_every_root_and_forwards_only_an_actor() {
    {
        let (physics, mut scene, root) = drive(true);
        let call = buoyancy_call(root, 0.8);
        assert_eq!(
            scene.scene_call(&call, None, Some(&physics)),
            SceneAnswer::Value(SceneValue::Void)
        );
        assert_eq!(scene.objects.buoyancy(root), 0.8, "the root's stored value");
        assert_eq!(
            scene.buoyancy_forwarded,
            vec![(root, 0.8)],
            "the actor write the handler ran"
        );
    }
    {
        let (physics, mut scene, root) = drive(false);
        let call = buoyancy_call(root, 0.5);
        assert_eq!(
            scene.scene_call(&call, None, Some(&physics)),
            SceneAnswer::Value(SceneValue::Void)
        );
        assert_eq!(
            scene.objects.buoyancy(root),
            0.5,
            "the pin's setter stores on every path"
        );
        assert!(
            scene.buoyancy_forwarded.is_empty(),
            "a root without an actor forwards nothing"
        );
    }
}

/// The store runs without a worker at all: `physics: None` answers the
/// handler's actor guard false, the root's stored value still takes the
/// write, and no record exists for a forward that could not run.
#[test]
fn buoyancy_stores_without_a_worker_to_forward_to() {
    let mut scene = object_scene(
        vec![box_group(
            0x4660_A003,
            Uuid::from_u128(0x4660_A00B),
            [128.0, 128.0, 40.0],
        )],
        drive_cull(),
    );
    let root = scene.objects.physics_roots()[0];
    let call = buoyancy_call(root, 0.7);
    assert_eq!(
        scene.scene_call(&call, None, None),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.buoyancy(root),
        0.7,
        "the pin's setter stores m_buoyancy without an actor"
    );
    assert!(scene.buoyancy_forwarded.is_empty(), "no worker, no forward");
}

/// The worn attachment (`LSLSystemAPI.cs` 2402's guard, then the property's
/// attachment branch at 1748-1752 falling through to the store): the root's
/// value stores — the fall-through the pin runs — and nothing forwards, the
/// wearer's route (`SetWearerBuoyancy`) having no Ferroan writer.
#[test]
fn buoyancy_stores_a_worn_attachment_without_forwarding() {
    let (physics, mut scene, root) = drive(true);
    scene.objects.set_attachment(root, 0);
    let call = buoyancy_call(root, 0.6);
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.buoyancy(root),
        0.6,
        "the attachment's fall-through stores"
    );
    assert!(
        scene.buoyancy_forwarded.is_empty(),
        "the wearer's route is not ported; nothing forwards"
    );
}

/// The move pair on a worn attachment: the group's attachment branches
/// (`SceneObjectGroup.cs` 3669-3674 and 3700-3704) route on to the wearer's
/// presence and store nothing of the group's, so both calls answer the void
/// with the remember untouched and no forward.
#[test]
fn move_and_stop_move_ignore_a_worn_attachment() {
    let (physics, mut scene, root) = drive(true);
    scene.objects.set_attachment(root, 0);
    let arm = move_call(root, [130.0, 128.0, 40.0], 1.5);
    assert_eq!(
        scene.scene_call(&arm, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    let stop = stop_move_call(root);
    assert_eq!(
        scene.scene_call(&stop, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.move_state(root),
        None,
        "the wearer's mechanism stores nothing of the group's"
    );
    assert!(scene.move_forwarded.is_empty(), "nothing forwards");
}

/// The hover trio on a worn attachment: the group's attachment branch
/// (`SceneObjectGroup.cs` 3868-3874, "while worn the prims have no actor")
/// routes on to the wearer's presence, which Ferroan does not port, so all
/// three answer the void with nothing stored and nothing forwarded.
#[test]
fn the_hover_trio_refuses_a_worn_attachment() {
    let (physics, mut scene, root) = drive(true);
    scene.objects.set_attachment(root, 0);
    let calls = [
        hover_call(
            ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
            root,
            5.0,
            0,
            1.5,
        ),
        stop_hover_call(root),
        hover_call(
            ferroan_scripting::scene_ids::SCENE_GROUND_REPEL,
            root,
            5.0,
            1,
            1.0,
        ),
    ];
    for call in calls {
        assert_eq!(
            scene.scene_call(&call, None, Some(&physics)),
            SceneAnswer::Value(SceneValue::Void),
            "func {} on a worn group",
            call.func
        );
    }
    assert_eq!(
        scene.objects.hover_state(root),
        None,
        "a worn group stores no hover"
    );
    assert!(scene.hover_forwarded.is_empty(), "nothing forwards");
}

/// The hover's two halves: a nonzero height remembers all five group fields
/// and forwards the set (`SceneObjectGroup.cs` 3885-3904), and the water
/// flag picks the type — zero `Ground` (0), nonzero `GroundAndWater` (1),
/// `LSLSystemAPI.cs` 2409-2412.
#[test]
fn hover_sets_the_remember_and_the_water_flag_picks_the_type() {
    let (physics, mut scene, root) = drive(true);
    let dry = hover_call(
        ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
        root,
        5.0,
        0,
        1.5,
    );
    assert_eq!(
        scene.scene_call(&dry, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.hover_state(root),
        Some(crate::stored_scene::HoverState {
            active: true,
            height: 5.0,
            hover_type: 0,
            tau: 1.5,
            repel: false,
        }),
        "the dry hover remembers all five fields"
    );
    let wet = hover_call(
        ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
        root,
        6.0,
        1,
        2.0,
    );
    assert_eq!(
        scene.scene_call(&wet, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.hover_state(root),
        Some(crate::stored_scene::HoverState {
            active: true,
            height: 6.0,
            hover_type: 1,
            tau: 2.0,
            repel: false,
        }),
        "the water flag picked GroundAndWater"
    );
    assert_eq!(
        scene.hover_forwarded,
        vec![
            (
                root,
                HoverWrite::Set {
                    height: 5.0,
                    hover_type: 0,
                    tau: 1.5,
                    repel: false,
                }
            ),
            (
                root,
                HoverWrite::Set {
                    height: 6.0,
                    hover_type: 1,
                    tau: 2.0,
                    repel: false,
                }
            ),
        ],
        "both forwards, in call order"
    );
}

/// The zero height (`SceneObjectGroup.cs` 3897-3908): it clears the active
/// flag and only the active flag — the remembered height, type, tau and
/// repel stay as they were, and the worker's seam runs the same clear.
#[test]
fn a_zero_height_clears_the_active_flag_and_keeps_the_remember() {
    let (physics, mut scene, root) = drive(true);
    let set = hover_call(
        ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
        root,
        5.0,
        1,
        1.5,
    );
    assert_eq!(
        scene.scene_call(&set, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    let zero = hover_call(
        ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
        root,
        0.0,
        0,
        0.0,
    );
    assert_eq!(
        scene.scene_call(&zero, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.hover_state(root),
        Some(crate::stored_scene::HoverState {
            active: false,
            height: 5.0,
            hover_type: 1,
            tau: 1.5,
            repel: false,
        }),
        "the zero height cleared only the active flag"
    );
    assert_eq!(
        scene.hover_forwarded,
        vec![
            (
                root,
                HoverWrite::Set {
                    height: 5.0,
                    hover_type: 1,
                    tau: 1.5,
                    repel: false,
                }
            ),
            (root, HoverWrite::Clear),
        ],
        "the set and the clear, in call order"
    );
}

/// `llGroundRepel` remembers the repel flag with the rest (`repel: true` on
/// the group's `SetHoverHeight`, `LSLSystemAPI.cs` 2428), and `llStopHover`
/// — the group's zero height (`SceneObjectPart.cs` 2778-2781) — clears the
/// active flag and leaves that remembered repel as it was, the stop's own
/// repel defaulting false and carrying nothing into the remember.
#[test]
fn ground_repel_remembers_the_repel_flag_and_stop_hover_clears_it() {
    let (physics, mut scene, root) = drive(true);
    let repel = hover_call(
        ferroan_scripting::scene_ids::SCENE_GROUND_REPEL,
        root,
        4.0,
        0,
        1.0,
    );
    assert_eq!(
        scene.scene_call(&repel, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.hover_state(root),
        Some(crate::stored_scene::HoverState {
            active: true,
            height: 4.0,
            hover_type: 0,
            tau: 1.0,
            repel: true,
        }),
        "the repel call remembers its flag"
    );
    let stop = stop_hover_call(root);
    assert_eq!(
        scene.scene_call(&stop, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.hover_state(root),
        Some(crate::stored_scene::HoverState {
            active: false,
            height: 4.0,
            hover_type: 0,
            tau: 1.0,
            repel: true,
        }),
        "the stop cleared only the active flag"
    );
    assert_eq!(
        scene.hover_forwarded,
        vec![
            (
                root,
                HoverWrite::Set {
                    height: 4.0,
                    hover_type: 0,
                    tau: 1.0,
                    repel: true,
                }
            ),
            (root, HoverWrite::Clear),
        ],
        "the repel's set and the stop's clear"
    );
}

/// A root without the `PrimFlags.Physics` bit holds no actor, and the move
/// pair stores nothing and forwards nothing against it — the pin's
/// `pa is not null` (3680-3681, 3713-3714) answering false — while the
/// hover trio's LSL guard (2408, 2417, 2424) refuses the same part before
/// its two guards even read.
#[test]
fn the_families_refuse_a_part_without_an_actor() {
    let (physics, mut scene, root) = drive(false);
    let arm = move_call(root, [130.0, 128.0, 40.0], 1.5);
    assert_eq!(
        scene.scene_call(&arm, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.move_state(root),
        None,
        "a root without an actor stores nothing"
    );
    let calls = [
        hover_call(
            ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
            root,
            5.0,
            0,
            1.5,
        ),
        stop_hover_call(root),
        hover_call(
            ferroan_scripting::scene_ids::SCENE_GROUND_REPEL,
            root,
            5.0,
            1,
            1.0,
        ),
    ];
    for call in calls {
        assert_eq!(
            scene.scene_call(&call, None, Some(&physics)),
            SceneAnswer::Value(SceneValue::Void),
            "func {} on an actor-less part",
            call.func
        );
    }
    assert_eq!(scene.objects.hover_state(root), None, "nothing stored");
    assert!(scene.move_forwarded.is_empty(), "nothing forwarded");
    assert!(scene.hover_forwarded.is_empty(), "nothing forwarded");
}

/// The six calls' missing arguments: each answers the frame's failure with
/// its own message, the way the target row's four do, and the store and the
/// record stay empty — a call without its arguments ran nothing.
#[test]
fn the_six_calls_answer_a_failure_for_missing_arguments() {
    let (physics, mut scene, root) = drive(true);
    let mut no_vector = move_call(root, [130.0, 128.0, 40.0], 1.0);
    no_vector.args.vectors.clear();
    assert_eq!(
        scene.scene_call(&no_vector, None, Some(&physics)),
        SceneAnswer::Failed("llMoveToTarget arrived without its vector".into())
    );
    let mut no_tau = move_call(root, [130.0, 128.0, 40.0], 1.0);
    no_tau.args.floats.clear();
    assert_eq!(
        scene.scene_call(&no_tau, None, Some(&physics)),
        SceneAnswer::Failed("llMoveToTarget arrived without its float".into())
    );
    let mut no_value = buoyancy_call(root, 0.5);
    no_value.args.floats.clear();
    assert_eq!(
        scene.scene_call(&no_value, None, Some(&physics)),
        SceneAnswer::Failed("llSetBuoyancy arrived without its float".into())
    );
    let hover = ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT;
    let mut no_height = hover_call(hover, root, 5.0, 0, 1.5);
    no_height.args.floats.clear();
    assert_eq!(
        scene.scene_call(&no_height, None, Some(&physics)),
        SceneAnswer::Failed("llSetHoverHeight arrived without its first float".into())
    );
    let mut no_water = hover_call(hover, root, 5.0, 0, 1.5);
    no_water.args.ints.clear();
    assert_eq!(
        scene.scene_call(&no_water, None, Some(&physics)),
        SceneAnswer::Failed("llSetHoverHeight arrived without its integer".into())
    );
    let mut no_second = hover_call(hover, root, 5.0, 0, 1.5);
    no_second.args.floats.truncate(1);
    assert_eq!(
        scene.scene_call(&no_second, None, Some(&physics)),
        SceneAnswer::Failed("llSetHoverHeight arrived without its second float".into())
    );
    let repel = ferroan_scripting::scene_ids::SCENE_GROUND_REPEL;
    let mut no_repel_height = hover_call(repel, root, 5.0, 0, 1.5);
    no_repel_height.args.floats.clear();
    assert_eq!(
        scene.scene_call(&no_repel_height, None, Some(&physics)),
        SceneAnswer::Failed("llGroundRepel arrived without its first float".into())
    );
    let mut no_repel_water = hover_call(repel, root, 5.0, 0, 1.5);
    no_repel_water.args.ints.clear();
    assert_eq!(
        scene.scene_call(&no_repel_water, None, Some(&physics)),
        SceneAnswer::Failed("llGroundRepel arrived without its integer".into())
    );
    let mut no_repel_tau = hover_call(repel, root, 5.0, 0, 1.5);
    no_repel_tau.args.floats.truncate(1);
    assert_eq!(
        scene.scene_call(&no_repel_tau, None, Some(&physics)),
        SceneAnswer::Failed("llGroundRepel arrived without its second float".into())
    );
    assert_eq!(scene.objects.move_state(root), None, "nothing stored");
    assert_eq!(scene.objects.hover_state(root), None, "nothing stored");
    assert!(scene.buoyancy_forwarded.is_empty(), "nothing forwarded");
}

/// The gone part: an owner the region does not hold answers the void for all
/// six, as the pin's null host does — `m_host?.ParentGroup` (2352, 2365) and
/// `m_host?.PhysActor` (2408, 2417, 2424) resolving to nothing before any
/// guard, store or forward.
#[test]
fn the_six_calls_answer_void_for_a_gone_part() {
    let mut scene = object_scene(
        vec![box_group(
            0x4660_A004,
            Uuid::from_u128(0x4660_A00C),
            [128.0, 128.0, 40.0],
        )],
        drive_cull(),
    );
    let gone = 99999u32;
    let calls = [
        move_call(gone, [130.0, 128.0, 40.0], 1.0),
        stop_move_call(gone),
        buoyancy_call(gone, 0.5),
        hover_call(
            ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
            gone,
            5.0,
            0,
            1.5,
        ),
        stop_hover_call(gone),
        hover_call(
            ferroan_scripting::scene_ids::SCENE_GROUND_REPEL,
            gone,
            5.0,
            1,
            1.0,
        ),
    ];
    for call in calls {
        assert_eq!(
            scene.scene_call(&call, None, None),
            SceneAnswer::Value(SceneValue::Void),
            "func {} on a gone part",
            call.func
        );
    }
    assert!(scene.move_forwarded.is_empty(), "nothing forwarded");
    assert!(scene.hover_forwarded.is_empty(), "nothing forwarded");
    assert!(scene.buoyancy_forwarded.is_empty(), "nothing forwarded");
}

/// The guard families on one mixed-flag linkset — a physical root and a
/// non-physical child caller. The hover trio refuses the child at the LSL
/// caller guard (`LSLSystemAPI.cs` 2408, 2417, 2424: the calling part holds
/// no actor), the move pair arms through the group's root read
/// (`SceneObjectGroup.cs` 3679-3680) and the buoyancy body addresses the
/// root directly (2403) — the three families' guards telling each other
/// apart on the one linkset where they diverge.
#[test]
fn the_hover_trio_refuses_a_child_caller_the_move_pair_does_not() {
    let config =
        ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n")
            .unwrap();
    let physics = Physics::start(&config, 1.0 / 11.0).unwrap();
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics.set_scene_terrain(&vec![25.0; cells]).unwrap();
    let owner = Uuid::from_u128(0x4660_A005);
    let root_uuid = Uuid::from_u128(0x4660_A006);
    let child_uuid = Uuid::from_u128(0x4660_A007);
    let mut root = crate::xml::blank_part();
    root.uuid = root_uuid;
    root.name = "Q466a linkset root".to_owned();
    root.owner_id = owner;
    root.group_position = [128.0, 128.0, 40.0];
    let mut child = crate::xml::blank_part();
    child.uuid = child_uuid;
    child.name = "Q466a linkset child".to_owned();
    child.owner_id = owner;
    child.offset = [1.0, 0.0, 0.0];
    child.link_num = 2;
    let mut group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
    };
    group.parts[0].flags |= 1; // the root physical, the child not
    let mut scene = object_scene(vec![group], drive_cull());
    sync_prim_bodies(&physics, &mut scene, true);
    let root_id = scene.objects.physics_roots()[0];
    let child_id = scene
        .objects
        .local_id_of_uuid(child_uuid)
        .expect("the child admitted");

    // The hover trio: the caller guard refuses the child, so nothing stores
    // and nothing forwards — for the child or the root.
    let calls = [
        hover_call(
            ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
            child_id,
            5.0,
            0,
            1.5,
        ),
        stop_hover_call(child_id),
        hover_call(
            ferroan_scripting::scene_ids::SCENE_GROUND_REPEL,
            child_id,
            5.0,
            1,
            1.0,
        ),
    ];
    for call in calls {
        assert_eq!(
            scene.scene_call(&call, None, Some(&physics)),
            SceneAnswer::Value(SceneValue::Void),
            "func {} from the child caller",
            call.func
        );
    }
    assert_eq!(scene.objects.hover_state(root_id), None, "nothing stored");
    assert!(scene.hover_forwarded.is_empty(), "nothing forwarded");

    // The move pair: the group reads the root's actor, and the child's call
    // arms the root's remember and forwards the root's request.
    let arm = move_call(child_id, [130.0, 128.0, 40.0], 1.5);
    assert_eq!(
        scene.scene_call(&arm, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.move_state(root_id),
        Some(MoveState {
            active: true,
            target: [130.0, 128.0, 40.0],
            tau: 1.5,
        }),
        "the child's call armed the root"
    );

    // The buoyancy: the LSL body addresses the root part directly (2403),
    // so the child's call stores and forwards on the root.
    let buoy = buoyancy_call(child_id, 0.8);
    assert_eq!(
        scene.scene_call(&buoy, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.buoyancy(root_id),
        0.8,
        "the child's call stored the root"
    );
    assert_eq!(
        scene.move_forwarded,
        vec![(
            root_id,
            MoveWrite::Arm {
                target: [130.0, 128.0, 40.0],
                tau: 1.5
            }
        )],
        "the move's forward names the root"
    );
    assert_eq!(
        scene.buoyancy_forwarded,
        vec![(root_id, 0.8)],
        "the buoyancy's forward names the root"
    );
}
