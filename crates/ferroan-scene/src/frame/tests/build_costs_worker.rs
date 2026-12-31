// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q919's worker-backed half of the build window's costs: what the two
//! `ResourceCostSelected` lists answer over a linkset the worker has **welded**,
//! and what all three doors answer once the worker has **left**.
//!
//! The caps' recording (`build_costs` in `fixtures/viewer-bakes/README.md`)
//! drives the three handlers over a scene `SceneHelpers` builds, and no case in
//! it links two parts. The pin reads `part.PhysActor.PhysicsCost`, and a part
//! the physics module has welded into its root's compound keeps that actor at
//! the pin — `JoltPrim.cs` 2395-2405 turns each child into a `CompoundChild` of
//! the root and releases nothing of the child's own — while Ferroan's weld takes
//! the child out of the scene's part table and keeps its cook under the root.
//! The review measured the difference: a two-box physical linkset with its child
//! welded read a selected-part cost of `0.103999` and a selected-root total of
//! `1.103999` here and `1` and `2` at the pin, because the count the pin answers
//! for a welded child came back empty and the cost fell to the scale-dependent
//! default at `SceneObjectPart.cs` 1897-1901.
//!
//! Nothing but a real worker reaches that state. A weld is `DrainDirtyLinksets`
//! at the top of a simulate, so the rig steps once and reads, and the figure it
//! must answer is the pin's, which no worker-less scene can produce. The two
//! per-part counts below are read off `fixtures/jolt-record/resize-cells.txt`,
//! the pin's own harness for a welded linkset, whose `linkroot` case places a
//! hollow root and solid box children on flat terrain and reads each part's
//! actor at four phases:
//!
//! - `resize-cells.txt:197` — `cook linkroot resting root hulls 4 volume ...
//!   cost 40800000 ... kind hulls(prim x4)`: a hollow one-metre box, physical,
//!   is four cells and its `PhysicsCost` is 4.0f.
//! - `resize-cells.txt:198-199` — `state linkroot resting west handle 0 ...`
//!   and then `cook linkroot resting west hulls 1 ... cost 3F800000 ... kind
//!   box`: a one-metre solid box whose handle is **0**, which is the weld, and
//!   whose `HullCount` is 1 and whose `PhysicsCost` is 1.0f.
//!
//! The sums that follow are `SceneObjectGroup.GetSelectedCosts` (2757-2774) over
//! those counts. Every part of the recording is physical, so `SimulationCost` is
//! 1.0 and `StreamingCost` the constant 1.0 (`SceneObjectPart.cs` 1906-1927),
//! and the three are summed over every part of the group in the group's order.
//!
//! What each test witnesses, and what a mutation of the read would cost it:
//!
//! - `a_welded_child_prices_its_own_hull_count_in_the_selection`: the review's
//!   own state, two solid boxes. A handler that kept asking for the child's
//!   **body** — the read that answered empty before this fix — fails on both
//!   lists, and the `GetObjectCost` assertion beside it holds the simple
//!   branch's actor-independent numbers, so a weld that moved the group's sums
//!   would fail there too.
//! - `a_hollow_root_and_a_solid_child_price_five_between_them`: the same two
//!   lists on a linkset whose two parts carry counts a recording tells apart, 4
//!   and 1. This is the rig that can tell "the child's own count" from "the
//!   root's": a door that read the root's count for the child answers 8, one
//!   that read the child's for the root answers 2, and the defect it replaces
//!   answers 4.103999.
//! - `a_four_part_welded_linkset_prices_each_child_through_its_own_record`:
//!   three welded children whose counts differ, solid, hollow, solid. The
//!   engine reads a welded child's record through an index by child local id
//!   (the fix for the review's quadratic lookup), and this is the rig that
//!   tells one child's record from another's: a position that belonged to a
//!   different child prices the middle child at 1 where its own cook is 4, and
//!   the group's sum moves with it.
//! - `a_refused_read_fails_the_request_and_a_part_with_no_actor_does_not`: a
//!   worker that has been stopped, which is the second finding's state. Its four
//!   arms are written out above the test; the mutation each refuses is a refusal
//!   flattened back into `None`, which the first two arms catch at `0.103999`,
//!   and a refusal turned into a failure of every read, which the third catches
//!   on a simple group and the fourth on a `none`-shaped one.

use super::*;

/// The worker's step, as the mass rig's and the falling-body test's take: the
/// recording's heartbeat, 1/11 s, not the frame's. `Physics::start` takes it as
/// an `f32` and `Physics::heartbeat` as an `f64`, so the one figure is written
/// once and widened where it is used.
const BUILD_COSTS_STEP: f32 = 1.0 / 11.0;

/// The two parts of both rigs, and the owner both carry.
const BUILD_COSTS_ROOT_UUID: u128 = 0x9191;
const BUILD_COSTS_CHILD_UUID: u128 = 0x9192;
const BUILD_COSTS_OWNER: u128 = 0x919f;

/// Where both rigs stand their parts: the mass rig's height, on the 25 m terrain
/// every object rig sets.
const BUILD_COSTS_AT: [f32; 3] = [128.5, 64.5, 40.0];

/// A rig's worker, the scene that owns the placed parts, and the first root.
struct BuildCostsRig {
    physics: Physics,
    scene: Scene,
    root: u32,
}

impl BuildCostsRig {
    /// The linkset's child: the second local id the group holds, root first.
    fn child(&self) -> u32 {
        self.scene
            .objects
            .group_locals(self.root)
            .and_then(|locals| locals.get(1).copied())
            .expect("the linkset holds a child")
    }

    /// The linkset's children in link order: every local id the group holds
    /// after the root, which is the runtime link order Q71 keeps.
    fn children(&self) -> Vec<u32> {
        self.scene
            .objects
            .group_locals(self.root)
            .map(|locals| locals.into_iter().skip(1).collect())
            .expect("the linkset holds children")
    }

    /// One step, which is what welds the child: the drain rebuilds each marked
    /// root at the top of the next simulate (`DrainDirtyLinksets`,
    /// `JoltScene.cs` 2743-2783) and `link` only records the membership.
    fn settle(&self) {
        self.physics
            .heartbeat(f64::from(BUILD_COSTS_STEP))
            .expect("the settling step");
    }

    /// `ResourceCostSelected`'s `selected_roots` sums over `ids`.
    fn roots(&self, ids: &[Uuid]) -> Result<BuildSelectedCosts, TerrainError> {
        self.scene.selected_root_costs(Some(&self.physics), ids)
    }

    /// `ResourceCostSelected`'s `selected_prims` sums over `ids`.
    fn prims(&self, ids: &[Uuid]) -> Result<BuildSelectedCosts, TerrainError> {
        self.scene.selected_part_costs(Some(&self.physics), ids)
    }

    /// The hull count of one placed part or of one the weld has taken, the read
    /// this row added beside `scene_prim_body_state`.
    fn hulls(&self, local: u32) -> Option<u32> {
        self.physics
            .scene_prim_hull_count(local)
            .expect("the engine answers")
    }

    /// Whether the worker holds a **body** for one part, which a weld takes away.
    fn has_body(&self, local: u32) -> bool {
        self.physics
            .scene_prim_body_state(local)
            .expect("the engine answers")
            .is_some()
    }
}

/// A rig of `groups`, placed in a real worker: the culling settings every object
/// test uses with the interest list off, the terrain the mass rig's stands on,
/// and `sync_prim_bodies`' whole-scene pass, which is the placement the region's
/// first frame runs.
fn build_costs_rig(groups: Vec<crate::ObjectGroup>) -> BuildCostsRig {
    let config = default_jolt_config().expect("the Jolt config parses");
    let physics = Physics::start(&config, BUILD_COSTS_STEP).expect("the worker starts");
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics
        .set_scene_terrain(&vec![25.0; cells])
        .expect("the terrain");
    let mut scene = object_scene(
        groups,
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    sync_prim_bodies(&physics, &mut scene, true);
    let root = *scene
        .objects
        .physics_roots()
        .first()
        .expect("the placement admits no root");
    BuildCostsRig {
        physics,
        scene,
        root,
    }
}

/// What one part of a rig's linkset is: the three shapes the cost model reads
/// apart.
#[derive(Clone, Copy)]
enum RigShape {
    /// A solid one-metre box. It cooks to one convex hull and `UsesComplexCost`
    /// (1869-1879) is false for it.
    Solid,
    /// The hollow one-metre box `fixtures/jolt-record/resize-cells.txt` 197
    /// reads at four cells. Same shape type as [`RigShape::Solid`], so the group
    /// is still simple; only its count differs.
    Hollow,
    /// `PhysShapeType.none` (`ExtraPhysicsData.cs` 33), which makes the group
    /// complex and its `PhysicsCost` the 1886-1887 zero — read **before** the
    /// actor, so a part of this shape never asks the engine anything.
    None,
}

/// A linkset of placed one-metre boxes: the root at `BUILD_COSTS_AT` and one
/// child per remaining shape, two metres further along its x for each. Every
/// part carries the `Physics` flag, so the worker welds them all into the
/// root's compound.
///
/// The shapes are what makes a rig able to refuse the wrong source: counts a
/// recording tells apart, 4 and 1, and a shape whose actor is never read. A
/// linkset of more than two parts is what tells one child's record from
/// another's: the engine indexes the welded records by child local id, and a
/// position that belonged to a different child would price that child at the
/// wrong count.
fn linkset_of(shapes: &[RigShape]) -> crate::ObjectGroup {
    let mut group = group_of(shapes[0], BUILD_COSTS_ROOT_UUID);
    group.parts[0].link_num = 1;
    group.parts[0].flags |= crate::prim_flags::PHYSICS;
    for (index, &shape) in shapes.iter().enumerate().skip(1) {
        let mut kid = group_of(shape, BUILD_COSTS_CHILD_UUID + (index - 1) as u128);
        kid.parts[0].link_num = (index + 1) as i32;
        kid.parts[0].flags |= crate::prim_flags::PHYSICS;
        kid.parts[0].offset = [2.0 * index as f32, 0.0, 0.0];
        group.parts.push(kid.parts.remove(0));
    }
    group
}

/// The two-part linkset the first two rigs stand on.
fn linkset(root: RigShape, child: RigShape) -> crate::ObjectGroup {
    linkset_of(&[root, child])
}

/// One part of a linkset, standing at `BUILD_COSTS_AT`.
fn group_of(shape: RigShape, uuid: u128) -> crate::ObjectGroup {
    let mut group = match shape {
        RigShape::Hollow => hollow_group(uuid, owner(), BUILD_COSTS_AT),
        RigShape::Solid | RigShape::None => box_group(uuid, owner(), BUILD_COSTS_AT),
    };
    if let RigShape::None = shape {
        // The figure is written here and not named because `SHAPE_NONE` is
        // private to `scene_build_costs`, which is the module under test.
        group.parts[0].physics_shape_type = 1;
    }
    group
}

fn owner() -> Uuid {
    Uuid::from_u128(BUILD_COSTS_OWNER)
}

/// `PhysicsCost` is the actor's `ComplexityCount` and `PhysicsCostIsShapeCount`
/// is true, so the count leaves the part's own number untouched
/// (`SceneObjectPart.cs` 1891-1896, `JoltPrim.cs` 273-277). Both parts of both
/// rigs are physical, so `SimulationCost` is 1.0 each and `StreamingCost` the
/// constant 1.0 (`SceneObjectPart.cs` 1906-1927).
///
/// The review's state, and the two figures it measured at the pin: `1` for the
/// selected part and `2` for the selected root.
#[test]
fn a_welded_child_prices_its_own_hull_count_in_the_selection() {
    let rig = build_costs_rig(vec![linkset(RigShape::Solid, RigShape::Solid)]);
    let child = rig.child();
    assert_ne!(child, rig.root, "the child resolved to the root");
    let child_uuid = Uuid::from_u128(BUILD_COSTS_CHILD_UUID);

    // The state the review measured, asserted rather than assumed: the child has
    // a body of its own before the step and none after, which is the weld, and
    // its count is still readable where its body state is not.
    assert!(
        rig.has_body(child),
        "the child held no body before the step, so nothing welds below"
    );
    rig.settle();
    assert!(
        !rig.has_body(child),
        "the child still holds a body, so the weld has not taken it"
    );
    // One convex hull each: the solid one-metre box the recording's `west` part
    // is (`resize-cells.txt:199`, `hulls 1 ... kind box`).
    assert_eq!(
        rig.hulls(child),
        Some(1),
        "the welded child answers no count"
    );
    assert_eq!(rig.hulls(rig.root), Some(1));

    // `selected_prims` names the part: its own `PhysicsCost`, 1.0f
    // (`resize-cells.txt:199`, `cost 3F800000`), and not the 0.103999 the
    // scale-dependent default answers for a part whose count came back empty.
    let named = rig
        .prims(&[child_uuid])
        .expect("the worker answers for a part it holds a cook for");
    assert_eq!(named.physics, 1.0);
    assert_eq!(named.streaming, 1.0);
    assert_eq!(named.simulation, 1.0);

    // `selected_roots` names the group: the three getters summed over both parts
    // (`SceneObjectGroup.cs` 2757-2774), so the root's 1 and the child's 1 make
    // the 2 the pin answered.
    let summed = rig
        .roots(&[child_uuid])
        .expect("the worker answers for a part it holds a cook for");
    assert_eq!(summed.physics, 2.0);
    assert_eq!(summed.streaming, 2.0);
    assert_eq!(summed.simulation, 2.0);

    // The control beside them: `GetObjectCost` reads the group's two sums, and
    // this group is **not** complex — both parts are shape `prim` and neither is
    // a mesh — so `GetResourcesCosts` takes its simple branch (2748-2754) and
    // answers the part count and the constant 1 without reading an actor at all
    // (2709-2717). The weld moves no number here, which is why the review's two
    // figures were selection figures and not `GetObjectCost`'s.
    let cost = rig
        .scene
        .build_costs(Some(&rig.physics), &[child_uuid])
        .expect("a simple group reads no actor, so nothing declines")
        .into_iter()
        .find(|(id, _)| *id == child_uuid)
        .map(|(_, costs)| costs)
        .expect("the requested part resolved");
    assert_eq!(cost.linked_set_resource, 2.0);
    assert_eq!(cost.linked_set_physics, 2.0);
    assert_eq!(cost.resource, 1.0);
    assert_eq!(cost.physics, 1.0);
}

/// The same two lists on a linkset whose two parts carry counts a recording tells
/// apart: the hollow root at four cells (`resize-cells.txt:197`,
/// `hulls 4 ... cost 40800000` = 4.0f) and the solid box child at one
/// (`resize-cells.txt:199`, `hulls 1 ... cost 3F800000` = 1.0f), welded.
///
/// The two counts differing is what makes the rig able to refuse the wrong
/// source. A door that read the root's count for the child answers 4 + 4 = 8,
/// one that read the child's for the root answers 1 + 1 = 2, and the defect this
/// row replaces answers 4 + 0.103999, where 0.103999 is the scale-dependent
/// default at unit scale. Only "each part's own" answers 5.
#[test]
fn a_hollow_root_and_a_solid_child_price_five_between_them() {
    let rig = build_costs_rig(vec![linkset(RigShape::Hollow, RigShape::Solid)]);
    let child = rig.child();
    assert_ne!(child, rig.root, "the child resolved to the root");
    let root_uuid = Uuid::from_u128(BUILD_COSTS_ROOT_UUID);
    let child_uuid = Uuid::from_u128(BUILD_COSTS_CHILD_UUID);

    rig.settle();
    assert!(
        !rig.has_body(child),
        "the child still holds a body, so the weld has not taken it"
    );
    assert_eq!(
        rig.hulls(rig.root),
        Some(4),
        "the hollow root is not the four cells the recording read"
    );
    assert_eq!(rig.hulls(child), Some(1));

    let named = rig
        .prims(&[child_uuid])
        .expect("the worker answers for a part it holds a cook for");
    assert_eq!(named.physics, 1.0);
    let from_root = rig
        .prims(&[root_uuid])
        .expect("the worker answers for a part it holds a cook for");
    assert_eq!(from_root.physics, 4.0);

    let summed = rig
        .roots(&[child_uuid])
        .expect("the worker answers for a part it holds a cook for");
    assert_eq!(summed.physics, 5.0);
    assert_eq!(summed.streaming, 2.0);
    assert_eq!(summed.simulation, 2.0);
}

/// A four-part welded linkset — the hollow root and three children whose
/// counts a recording tells apart, solid, hollow, solid — priced through the
/// engine's index of the welded records. This is the rig that tells one
/// child's record from another's: the two-part rigs above hold a single child,
/// so a position that belonged to a different child could not show itself
/// there, while here the middle child's 4 differs from its neighbours' 1 and
/// the group's sum differs from every pairing of the wrong records.
///
/// The counts are the parts' own cooks, which the weld retains: the hollow box
/// at the four cells `resize-cells.txt:197` reads (`hulls 4 ... cost
/// 40800000` = 4.0f) and the solid box at the one hull `:199` reads (`hulls 1
/// ... cost 3F800000` = 1.0f). The sums are `GetSelectedCosts` (2757-2774)
/// over the four parts in the group's order: 4 + 1 + 4 + 1.
#[test]
fn a_four_part_welded_linkset_prices_each_child_through_its_own_record() {
    let rig = build_costs_rig(vec![linkset_of(&[
        RigShape::Hollow,
        RigShape::Solid,
        RigShape::Hollow,
        RigShape::Solid,
    ])]);
    let children = rig.children();
    assert_eq!(children.len(), 3, "the linkset holds three children");
    let child_uuids: Vec<Uuid> = (0..3)
        .map(|index| Uuid::from_u128(BUILD_COSTS_CHILD_UUID + index as u128))
        .collect();

    rig.settle();
    // The weld took every child out of the part table, and each still answers
    // its own cook.
    for &child in &children {
        assert!(
            !rig.has_body(child),
            "a child still holds a body, so the weld has not taken it"
        );
    }
    assert_eq!(
        rig.hulls(rig.root),
        Some(4),
        "the hollow root is not four cells"
    );
    for (index, &child) in children.iter().enumerate() {
        let expected = if index == 1 { 4 } else { 1 };
        assert_eq!(
            rig.hulls(child),
            Some(expected),
            "child {index} answers a count that is not its own cook"
        );
    }

    // Each child's own `PhysicsCost` on the selected-parts list: 1.0f for the
    // solid boxes and 4.0f for the hollow one, where a record that belonged to
    // a different child would answer the wrong one of the two.
    for (index, uuid) in child_uuids.iter().enumerate() {
        let named = rig
            .prims(&[*uuid])
            .expect("the worker answers for a part it holds a cook for");
        let expected = if index == 1 { 4.0 } else { 1.0 };
        assert_eq!(named.physics, expected, "child {index}'s own physics cost");
        assert_eq!(named.streaming, 1.0);
        assert_eq!(named.simulation, 1.0);
    }

    // The selected-roots list sums the group: 4 + 1 + 4 + 1 over the four
    // parts, and the constant 1.0 each for streaming and simulation.
    let summed = rig
        .roots(&[child_uuids[1]])
        .expect("the worker answers for a part it holds a cook for");
    assert_eq!(summed.physics, 10.0);
    assert_eq!(summed.streaming, 4.0);
    assert_eq!(summed.simulation, 4.0);
}

/// The engine's thread declining a read, and the three states that are not it.
///
/// Q919's second finding measured this on `ResourceCostSelected`: a placed box
/// read `1`, the physics worker stopped, the read came back `Refused(Stopped)`,
/// and the same request answered `0.103999` under a 200 — the cost model
/// flattened the refusal into the pin's null `PhysActor` and priced the part at
/// the scale-dependent default at `SceneObjectPart.cs` 1897-1898. The pin cannot
/// reach that state, its actor being a field on the part, so what this witnesses
/// is not a pin figure but the split the finding asked for: a declined read is a
/// Ferroan failure and answers as one, while a part the scene has not placed and
/// a region with no physics module are the pin's null actor and still cost the
/// 0.1.
///
/// [`Physics::stop`] is the drive Q530's stopped-worker test uses and the one
/// `Physics::stop`'s own doc asks for: a region's handle is owned by the frame
/// thread and dies with it, so the worker reaches this state only by leaving on
/// its own, and the join is what makes the refusal after it deterministic rather
/// than a race with the thread's exit.
///
/// Four arms, each refusing a different wrong answer:
///
/// - the two `ResourceCostSelected` lists decline, because `GetSelectedCosts`
///   (2757-2774) has no complex-cost test above its loop and reads an actor for
///   every part it names whatever the group's shapes;
/// - `GetObjectCost` over the same **simple** group does **not** decline, because
///   2709-2717's branch reads no actor. A fix that failed every read on a stopped
///   worker passes the first arm and fails this one;
/// - `GetObjectCost` over a group that **is** complex declines, through the solid
///   part whose actor is read like any other's;
/// - and a group whose every part is `none`-shaped does **not** decline, because
///   1886-1887's zero comes before the actor is read and there is nothing for the
///   engine to refuse. Without that last arm the third could be read for "any
///   complex group", and the laziness `physics_cost`'s thunk exists for would be
///   unwitnessed.
#[test]
fn a_refused_read_fails_the_request_and_a_part_with_no_actor_does_not() {
    let mut rig = build_costs_rig(vec![linkset(RigShape::Solid, RigShape::Solid)]);
    let child_uuid = Uuid::from_u128(BUILD_COSTS_CHILD_UUID);
    let root_uuid = Uuid::from_u128(BUILD_COSTS_ROOT_UUID);

    // The control the stop has to change: the review's own figure for a placed
    // box, `1`, read off the worker while it still runs.
    let before = rig
        .prims(&[child_uuid])
        .expect("the worker answers while it runs");
    assert_eq!(before.physics, 1.0);

    rig.physics.stop();

    for (name, read) in [
        ("selected_prims", rig.prims(&[child_uuid])),
        ("selected_roots", rig.roots(&[child_uuid])),
    ] {
        assert!(
            matches!(
                &read,
                Err(TerrainError::Physics(
                    ferroan_physics::NativeError::Refused(ferroan_physics::Refusal::Stopped)
                ))
            ),
            "{name} priced a part from a worker that declined to be asked, and \
             answered {read:?}"
        );
    }

    // `GetObjectCost` over the same group, which is simple: both parts are shape
    // `prim` and neither carries the mesh sculpt type, so 2748-2754's branch
    // answers the part count and the constant 1 without reading an actor at all.
    let simple = rig
        .scene
        .build_costs(Some(&rig.physics), &[child_uuid])
        .expect("a simple group reads no actor, so the worker's silence cannot reach it");
    let priced = *simple
        .iter()
        .find(|(id, _)| *id == child_uuid)
        .map(|(_, costs)| costs)
        .expect("the requested part resolved");
    assert_eq!(priced.linked_set_resource, 2.0);
    assert_eq!(priced.linked_set_physics, 2.0);
    assert_eq!(priced.resource, 1.0);
    assert_eq!(priced.physics, 1.0);

    // A complex group: the `none`-shaped child makes `UsesComplexCost` true for
    // the group, and 2720-2746's branch reads the **solid root's** actor like any
    // other part's, so the refusal reaches it. Its own worker, stopped: the first
    // rig's stop belongs to the first rig.
    let mut complex = build_costs_rig(vec![linkset(RigShape::Solid, RigShape::None)]);
    complex.physics.stop();
    assert!(
        matches!(
            complex
                .scene
                .build_costs(Some(&complex.physics), &[root_uuid]),
            Err(TerrainError::Physics(
                ferroan_physics::NativeError::Refused(ferroan_physics::Refusal::Stopped)
            ))
        ),
        "a complex group priced its parts from a worker that was never asked"
    );

    // The same group with **both** parts `none`. It is still complex, so
    // 2720-2746's branch runs, but every part's `PhysicsCost` is the 1886-1887
    // zero and no actor is read: the largest of the three getters is
    // `StreamingCost`'s 1 and `tmpcost` leaves 2734 holding `PhysicsCost`'s 0,
    // which 2738 accumulates. The pin answers these numbers with an actor or
    // without one, and so must a region whose worker has left — which is why this
    // rig's worker is stopped too: an arm that only holds while the worker runs
    // witnesses nothing about the refusal.
    let mut actorless = build_costs_rig(vec![linkset(RigShape::None, RigShape::None)]);
    actorless.physics.stop();
    let none_group = actorless
        .scene
        .build_costs(Some(&actorless.physics), &[root_uuid])
        .expect("no part of this group has an actor to read");
    let priced = *none_group
        .iter()
        .find(|(id, _)| *id == root_uuid)
        .map(|(_, costs)| costs)
        .expect("the requested part resolved");
    assert_eq!(priced.linked_set_resource, 2.0);
    assert_eq!(priced.linked_set_physics, 0.0);
    assert_eq!(priced.resource, 1.0);
    assert_eq!(priced.physics, 0.0);
}
