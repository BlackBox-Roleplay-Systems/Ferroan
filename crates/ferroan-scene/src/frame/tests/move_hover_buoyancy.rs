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
//! The gate under all six handlers is the region's placement of an actor, not
//! the part's own `PrimFlags.Physics` bit: `ApplyPhysics` gives a part an
//! actor unless it is phantom and not physical and not a volume detector
//! (`SceneObjectPart.cs` 2350-2366) and `ApplyPhysicsToParts` hands every part
//! the ROOT's effective flags (`SceneObjectGroup.cs` 3163-3178), so a plain
//! box holds one and the six calls drive it. The two linkset tests then tell
//! the guard families apart: the move pair's group methods read the root's
//! actor and the buoyancy body addresses the root directly, while the hover
//! trio's LSL body reads the calling part's actor first — a child the region
//! placed no actor for is refused a hover, and refuses nothing of the move
//! pair.

use super::*;
use crate::stored_scene::PhysicsDirty;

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
/// scene synced onto that worker, as the vehicle replay's worker test builds,
/// with the root's stored flag word `flags`. Returns the worker, the scene and
/// the root's local id.
///
/// The flag word is not the guard's question. `ApplyPhysics` gives a part an
/// actor unless it is phantom and not physical and not a volume detector
/// (`SceneObjectPart.cs` 2350-2366), so the word that leaves this box without
/// one is `PrimFlags.Phantom` — the flag the recording's non-physical section
/// carries (`MoveHoverBuoyancy.cs` 65-70 and 342), because that is how the
/// harness gets a null actor. A box with neither bit holds an actor and the
/// six calls drive it.
fn drive_flags(flags: u32) -> (Physics, Scene, u32) {
    let config =
        ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    let physics = Physics::start(&config, 1.0 / 11.0).unwrap();
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics.set_scene_terrain(&vec![25.0; cells]).unwrap();
    let owner = Uuid::from_u128(0x4660_A001);
    let mut group = box_group(0x4660_A002, owner, [128.0, 128.0, 40.0]);
    group.parts[0].flags |= flags;
    let mut scene = object_scene(vec![group], drive_cull());
    sync_prim_bodies(&physics, &mut scene, true);
    let root = scene.objects.physics_roots()[0];
    (physics, scene, root)
}

/// [`drive_flags`] with the root's `PrimFlags.Physics` bit set on `physical`
/// and nothing set on `false` — the plain box, which holds an actor either
/// way unless the word also carries `PrimFlags.Phantom`.
fn drive(physical: bool) -> (Physics, Scene, u32) {
    drive_flags(if physical {
        crate::prim_flags::PHYSICS
    } else {
        0
    })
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
        vec![(root, PhysicsDirty::Flags)],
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
/// nothing: the clear and the stamp are the stop's whole behaviour there. The
/// root is the phantom one, the only word that leaves this box without an
/// actor (`SceneObjectPart.cs` 2357-2366); a plain non-physical root holds
/// one and forwards the disarm like any other.
#[test]
fn stop_move_to_target_rides_the_terse_update_without_an_actor() {
    let (physics, mut scene, root) = drive_flags(crate::prim_flags::PHANTOM);
    scene.objects.take_physics_dirty();
    let stop = stop_move_call(root);
    assert_eq!(
        scene.scene_call(&stop, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.take_physics_dirty(),
        vec![(root, PhysicsDirty::Flags)],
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
/// a plain non-physical root stores and forwards too, its actor having been
/// made for it (2350-2366) — the bit is not the actor; and a phantom root
/// stores and sends nothing.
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
        assert_eq!(scene.objects.buoyancy(root), 0.5, "the stored value");
        assert_eq!(
            scene.buoyancy_forwarded,
            vec![(root, 0.5)],
            "the plain box holds an actor, so the write runs"
        );
    }
    {
        let (physics, mut scene, root) = drive_flags(crate::prim_flags::PHANTOM);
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

/// A root the region places no actor for holds nothing, and the move pair
/// stores nothing and forwards nothing against it — the pin's `pa is not
/// null` (3680-3681, 3713-3714) answering false — while the hover trio's LSL
/// guard (2408, 2417, 2424) refuses the same part before its two guards even
/// read. The root is the phantom one: `ApplyPhysics` nulls the actor in its
/// else, for a part that is phantom and not physical and not a volume
/// detector (`SceneObjectPart.cs` 2357-2366), which is the only word that
/// does it to this box.
#[test]
fn the_families_refuse_a_part_the_region_places_no_actor_for() {
    let (physics, mut scene, root) = drive_flags(crate::prim_flags::PHANTOM);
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

/// A plain box — neither `PrimFlags.Physics` nor `PrimFlags.Phantom` — holds
/// an actor, so all six calls drive it. This is the gate's own witness:
/// `ApplyPhysics` nulls the actor only in its else, for a part that is phantom
/// and not physical and not a volume detector (`SceneObjectPart.cs`
/// 2350-2366), and a placed part that is not physical still takes the write
/// (`JoltPrim.Targets.cs` 224-245 keeps an armed move or hover while
/// `!_isPhysical`). The recording cannot tell the two apart: its non-physical
/// section carries `PrimFlags.Phantom` (`MoveHoverBuoyancy.cs` 65-70 and 342),
/// one of the two words that do leave a part without an actor, so the oracle
/// passes whichever way the gate reads.
#[test]
fn a_plain_box_holds_an_actor_so_all_six_calls_drive_it() {
    let (physics, mut scene, root) = drive(false);
    let arm = move_call(root, [130.0, 128.0, 40.0], 1.5);
    assert_eq!(
        scene.scene_call(&arm, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.move_state(root),
        Some(MoveState {
            active: true,
            target: [130.0, 128.0, 40.0],
            tau: 1.5,
        }),
        "the plain box arms its move"
    );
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
        "the plain box repels"
    );
    let stop_hover = stop_hover_call(root);
    assert_eq!(
        scene.scene_call(&stop_hover, None, Some(&physics)),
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
        "the plain box stops hovering"
    );
    let buoyancy = buoyancy_call(root, 0.75);
    assert_eq!(
        scene.scene_call(&buoyancy, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.buoyancy(root),
        0.75,
        "the plain box stores its buoyancy"
    );
    scene.objects.take_physics_dirty();
    let stop_move = stop_move_call(root);
    assert_eq!(
        scene.scene_call(&stop_move, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    let state = scene
        .objects
        .move_state(root)
        .expect("the arm's remember survives the stop");
    assert!(!state.active, "the plain box stops moving");
    assert_eq!(state.target, [130.0, 128.0, 40.0]);
    assert_eq!(state.tau, 1.5);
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
        "the arm and the disarm both reached the worker"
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
        "the repel's set and the stop's clear both reached the worker"
    );
    assert_eq!(
        scene.buoyancy_forwarded,
        vec![(root, 0.75)],
        "the buoyancy write reached the worker"
    );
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

/// The guard families on the one linkset where they diverge — a physical root
/// and a child caller the region places no actor for. `ApplyPhysics` returns
/// before `AddToPhysics` for a child stored with `PhysShapeType.none`
/// (`SceneObjectPart.cs` 2342-2348), so the hover trio refuses that child at
/// the LSL caller guard (`LSLSystemAPI.cs` 2408, 2417, 2424: the calling part
/// holds no actor), while the move pair arms through the group's root read
/// (`SceneObjectGroup.cs` 3679-3680) and the buoyancy body addresses the root
/// directly (2403).
///
/// The child's own `PrimFlags.Physics` bit is not what makes it diverge:
/// `ApplyPhysicsToParts` hands every part the ROOT's effective flags
/// (`SceneObjectGroup.cs` 3163-3178 over `GetEffectiveObjectFlags`,
/// `SceneObjectPart.cs` 2645-2651), so a plain non-physical child of a
/// physical root holds an actor and all three families act from it — the test
/// after this one.
/// A two-part linkset — a physical root and one child — the child stored under
/// `child_shape` (`PhysShapeType`: `prim` 0, `none` 1, `ExtraPhysicsData.cs`
/// 30-36 at Pin10), on a real worker with the scene synced onto it. Returns
/// the worker, the scene, the root's local id and the child's.
fn linkset(child_shape: u8) -> (Physics, Scene, u32, u32) {
    let config =
        ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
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
    child.physics_shape_type = child_shape;
    let mut group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
    };
    group.parts[0].flags |= crate::prim_flags::PHYSICS; // the root physical
    let mut scene = object_scene(vec![group], drive_cull());
    sync_prim_bodies(&physics, &mut scene, true);
    let root_id = scene.objects.physics_roots()[0];
    let child_id = scene
        .objects
        .local_id_of_uuid(child_uuid)
        .expect("the child admitted");
    (physics, scene, root_id, child_id)
}

#[test]
fn the_hover_trio_refuses_a_child_caller_the_move_pair_does_not() {
    // `PhysShapeType.none`: the pin's `ApplyPhysics` returns before
    // `AddToPhysics` for a child stored with no shape (2342-2348), so this is
    // the child that holds no actor while its physical root does.
    let (physics, mut scene, root_id, child_id) = linkset(1);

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

/// A plain non-physical child of a physical root holds the actor the root's
/// flags made, so all three families act from that caller.
/// `ApplyPhysicsToParts` hands every part `m_rootPart.GetEffectiveObjectFlags()`
/// (`SceneObjectGroup.cs` 3163-3178) and `ApplyPhysics` reads `isPhysical` and
/// `isPhantom` out of the word it is given (`SceneObjectPart.cs` 2350-2351),
/// so the child's own `PrimFlags.Physics` bit is never consulted: the hover
/// trio's caller guard (2408, 2417, 2424) passes, and the group stores on the
/// root as it does for a call from the root itself.
#[test]
fn a_nonphysical_child_of_a_physical_root_holds_the_actor_the_roots_flags_made() {
    let (physics, mut scene, root_id, child_id) = linkset(0); // PhysShapeType.prim
    let hover = hover_call(
        ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
        child_id,
        5.0,
        1,
        1.5,
    );
    assert_eq!(
        scene.scene_call(&hover, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        scene.objects.hover_state(root_id),
        Some(crate::stored_scene::HoverState {
            active: true,
            height: 5.0,
            hover_type: 1,
            tau: 1.5,
            repel: false,
        }),
        "the child's call hovered the root"
    );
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
    assert_eq!(
        scene.hover_forwarded,
        vec![(
            root_id,
            HoverWrite::Set {
                height: 5.0,
                hover_type: 1,
                tau: 1.5,
                repel: false,
            }
        )],
        "the hover's forward names the root"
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
}

// ── The motion ──────────────────────────────────────────────────────────────
//
// The tests above witness the row's guards, stores and write shapes without
// stepping anything. These three step a real worker, because what the row buys
// a region is a prim that moves: the call has to travel from the LSL binding
// through the handler, the stored scene and the forward to the worker's target
// seam, and the body the region placed has to be the one that answers it.
//
// Every step here is deterministic, so none of these rides the wall clock:
// `drive` opens the worker with `[Jolt] PhysicsStepRate = 0`, which is one
// backend step per heartbeat (`Physics::effective_rate` 0.0, as the recorded
// course's test reads it), and `beat` asserts that count on every one. The
// three laws are the Q128 ones in `target_body`, and the pinned courses that
// record them bit for bit — `fixtures/jolt-record/targets.txt`,
// `hover-ground.txt` and `float-on-water.txt` — are replayed by the worker's
// own recorded-course test, which reaches the host seams (`arm_target`,
// `command_target`, `placed_views`) and so carries the recording's own harness
// parameters. The frame worker cannot: `target_settings` fixes the region's
// defaults — `LINEAR_DAMPING` 0.02, `MAX_LINEAR_SPEED` 500, `script_gravity`
// 1.0 — while the recordings carry the damping, gravity and ground each of
// them was taken with, so bit-exactness stays a host-level witness and what
// these three add is the frame's half of the chain: the motion, on the body
// the region placed, from a call a script made.

/// Where `drive` places the box: the region's middle, 15 m over the terrain.
const MOTION_AT: [f32; 3] = [128.0, 128.0, 40.0];

/// The terrain `drive` lays, in metres, and the waterless surface a
/// `HoverMeasure::Ground` spring aims at.
const MOTION_GROUND: f32 = 25.0;

/// One heartbeat, and the assertion that makes every test below
/// deterministic: rate 0 is exactly one backend step.
fn beat(physics: &Physics) {
    let stepped = physics
        .heartbeat(1.0 / 11.0)
        .expect("the worker takes the heartbeat");
    assert_eq!(stepped.count, 1, "rate 0 is one step per heartbeat");
}

/// The placed prim's position and velocity, read off the worker.
fn motion_of(physics: &Physics, root: u32) -> ([f32; 3], [f32; 3]) {
    let state = physics
        .scene_prim_state(root)
        .expect("the worker answers")
        .expect("a placed physical root has an actor");
    (state.position, state.velocity)
}

/// The distance from one position to another.
fn gap(from: [f32; 3], to: [f32; 3]) -> f32 {
    let delta = [from[0] - to[0], from[1] - to[1], from[2] - to[2]];
    (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt()
}

/// The speed a velocity vector carries.
fn speed_of(velocity: [f32; 3]) -> f32 {
    (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt()
}

/// The five checkpoints the two motion tests below read, in heartbeats of
/// 1/11 s: just under a second in, then out to ten times the 1.0 s tau.
const MOTION_CHECKS: [u32; 5] = [10, 30, 60, 90, 120];

/// The motion `llMoveToTarget` buys: a physical prim travels to its target and
/// settles there. The spring turns the body's gravity off
/// (`step_move_spring`'s `set_gravity(false)`) and writes its velocity every
/// slice, so the prim holds the height it was placed at while the gap closes.
/// The law is the critically damped one — `drag` equal to `stiffness` at
/// `frequency = 1 / tau`, the branch `step_general` takes — but the drive
/// carries the difference between the velocity it wrote and the one the body
/// answered with (`move_carry`, read back as `pose.velocity` on the next
/// slice), so the gap does not close on the bare curve. This test therefore
/// claims the motion's two ends and not its rate: a quarter of the twelve
/// metres covered in the first second, every checkpoint lower than the one
/// before it, and the last of them on the target and at rest.
#[test]
fn a_physical_prim_travels_to_its_target_and_settles() {
    let (physics, mut scene, root) = drive(true);
    let target = [MOTION_AT[0] + 12.0, MOTION_AT[1], MOTION_AT[2]];
    let call = move_call(root, target, 1.0);
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void),
        "the binding answers the pin's void"
    );
    assert_eq!(
        scene.move_forwarded,
        vec![(root, MoveWrite::Arm { target, tau: 1.0 })],
        "the handler forwarded the arm the motion runs on"
    );

    let mut gaps = Vec::new();
    let mut heights = Vec::new();
    let mut speeds = Vec::new();
    for beat_index in 1..=120u32 {
        beat(&physics);
        if !MOTION_CHECKS.contains(&beat_index) {
            continue;
        }
        let (position, velocity) = motion_of(&physics, root);
        gaps.push(gap(position, target));
        heights.push(position[2]);
        speeds.push(speed_of(velocity));
    }

    // The target is twelve metres east of where `drive` places the box, so the
    // distance covered is the gap the first checkpoint found subtracted from
    // twelve. A quarter of it is the claim; the measurement leaves the rest to
    // the carry, which is why this is not a bound on the curve.
    assert!(
        12.0 - gaps[0] > 3.0,
        "one second in the prim has covered more than a quarter of the twelve metres: {} covered, {gaps:?}",
        12.0 - gaps[0]
    );
    for pair in gaps.windows(2) {
        assert!(
            pair[1] < pair[0],
            "the gap must close at every checkpoint, not overshoot and wander: {gaps:?}"
        );
    }
    assert!(
        gaps[4] < 0.05,
        "the prim must settle on its target: {gaps:?}"
    );
    assert!(
        speeds[4] < 0.05,
        "and come to rest there, as the recorded course's settle witness reads: {}",
        speeds[4]
    );
    for (index, height) in heights.iter().enumerate() {
        assert!(
            (height - MOTION_AT[2]).abs() < 0.5,
            "the drive turns gravity off, so the height holds at checkpoint {index}: {height}"
        );
    }
}

/// The motion `llSetHoverHeight` buys: the prim holds the ground plus its
/// height. The worker refreshes the drive's environment every Update
/// (`step_target`'s `set_environment`, from the heightmap `set_scene_terrain`
/// laid), so the surface the spring aims at is the region's real ground and
/// not the flat zero the settings were built with — the prim descends from
/// where it was placed to 25 + 5 and stays there, gravity off while the hover
/// is armed, so it neither sinks to the terrain nor rises past its height.
#[test]
fn a_hovering_prim_holds_the_ground_plus_its_height() {
    let (physics, mut scene, root) = drive(true);
    let height = 5.0;
    let hold = MOTION_GROUND + height;
    let call = hover_call(
        ferroan_scripting::scene_ids::SCENE_SET_HOVER_HEIGHT,
        root,
        height,
        0,
        1.0,
    );
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void),
        "the binding answers the pin's void"
    );
    assert_eq!(
        scene.hover_forwarded,
        vec![(
            root,
            HoverWrite::Set {
                height,
                hover_type: 0,
                tau: 1.0,
                repel: false,
            }
        )],
        "the handler forwarded the hover the motion runs on"
    );

    let mut heights = Vec::new();
    let mut vertical = Vec::new();
    for beat_index in 1..=120u32 {
        beat(&physics);
        if !MOTION_CHECKS.contains(&beat_index) {
            continue;
        }
        let (position, velocity) = motion_of(&physics, root);
        heights.push(position[2]);
        vertical.push(velocity[2]);
    }

    assert!(
        heights[0] > MOTION_AT[2] - 5.0,
        "one second in the prim is still above its hold: {heights:?}"
    );
    for pair in heights.windows(2) {
        assert!(
            pair[1] < pair[0],
            "the prim descends to its height and stays above it, so every checkpoint is lower: {heights:?}"
        );
    }
    for (index, height) in heights.iter().enumerate() {
        assert!(
            *height > MOTION_GROUND + 0.5,
            "the hover holds the prim off the terrain at checkpoint {index}: {height}"
        );
    }
    assert!(
        (heights[4] - hold).abs() < 0.05,
        "the prim must settle at ground plus height ({hold}): {heights:?}"
    );
    assert!(
        vertical[4].abs() < 0.05,
        "and hold it, not oscillate past it: {}",
        vertical[4]
    );
}

/// The motion `llSetBuoyancy` buys, in two phases on one prim. With the stored
/// buoyancy at its default the body feels the whole region and falls; a value
/// past 1.0 inverts the factor, `script_gravity_factor` being
/// `(1 - buoyancy) * modifier`, so the same body rises. The setter writes the
/// factor to the body and wakes it (`ApplyScriptGravity`, `JoltPrim.cs`
/// 2018-2024) and stores the field the next walk's `step_target` reads back,
/// so the change reaches the body the region placed and not a copy of it.
#[test]
fn a_prim_falls_under_the_default_and_rises_when_buoyancy_inverts_gravity() {
    let (physics, mut scene, root) = drive(true);

    // The default: ten heartbeats of the whole region pulling down.
    for _ in 0..10 {
        beat(&physics);
    }
    let (fallen, _) = motion_of(&physics, root);
    assert!(
        fallen[2] < MOTION_AT[2] - 1.0,
        "the default buoyancy leaves the body under the full region: {}",
        fallen[2]
    );

    // Past 1.0 the factor inverts and the body rises out of the fall.
    let call = buoyancy_call(root, 2.0);
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void),
        "the binding answers the pin's void"
    );
    assert_eq!(
        scene.buoyancy_forwarded,
        vec![(root, 2.0)],
        "the handler forwarded the buoyancy the motion runs on"
    );
    for _ in 0..40 {
        beat(&physics);
    }
    let (risen, _) = motion_of(&physics, root);
    assert!(
        risen[2] > fallen[2] + 15.0,
        "buoyancy 2.0 must lift the body well clear of where it had fallen: {} after {}, risen {}",
        risen[2],
        fallen[2],
        risen[2] - fallen[2]
    );
    assert_eq!(
        scene.objects.buoyancy(root),
        2.0,
        "and the frame remembers the value the body moved on"
    );
}
