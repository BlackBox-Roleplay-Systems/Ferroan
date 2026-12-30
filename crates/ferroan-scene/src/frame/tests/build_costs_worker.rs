// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q919's worker-backed half of the build window's costs: what the two
//! `ResourceCostSelected` lists answer over a linkset the worker has **welded**.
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
//! - `resize-cells.txt:199-200` — `state linkroot resting west handle 0 ...`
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

    /// One step, which is what welds the child: the drain rebuilds each marked
    /// root at the top of the next simulate (`DrainDirtyLinksets`,
    /// `JoltScene.cs` 2743-2783) and `link` only records the membership.
    fn settle(&self) {
        self.physics
            .heartbeat(f64::from(BUILD_COSTS_STEP))
            .expect("the settling step");
    }

    /// `ResourceCostSelected`'s `selected_roots` sums over `ids`.
    fn roots(&self, ids: &[Uuid]) -> BuildSelectedCosts {
        self.scene.selected_root_costs(Some(&self.physics), ids)
    }

    /// `ResourceCostSelected`'s `selected_prims` sums over `ids`.
    fn prims(&self, ids: &[Uuid]) -> BuildSelectedCosts {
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

/// A two-part linkset of placed one-metre boxes: the root at `BUILD_COSTS_AT`
/// and the child two metres along its x. Both carry the `Physics` flag, so the
/// worker welds the child into the root's compound.
///
/// `hollow_root` puts the recording's hollow box at the root instead of the
/// solid one, which is what makes the two parts' counts a recording tells apart:
/// four cells against one hull.
fn linkset(hollow_root: bool) -> crate::ObjectGroup {
    let mut group = if hollow_root {
        hollow_group(BUILD_COSTS_ROOT_UUID, owner(), BUILD_COSTS_AT)
    } else {
        box_group(BUILD_COSTS_ROOT_UUID, owner(), BUILD_COSTS_AT)
    };
    let mut child = box_group(BUILD_COSTS_CHILD_UUID, owner(), BUILD_COSTS_AT);
    group.parts[0].link_num = 1;
    group.parts[0].flags |= crate::prim_flags::PHYSICS;
    child.parts[0].link_num = 2;
    child.parts[0].flags |= crate::prim_flags::PHYSICS;
    child.parts[0].offset = [2.0, 0.0, 0.0];
    group.parts.push(child.parts.remove(0));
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
    let rig = build_costs_rig(vec![linkset(false)]);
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
    // is (`resize-cells.txt:200`, `hulls 1 ... kind box`).
    assert_eq!(
        rig.hulls(child),
        Some(1),
        "the welded child answers no count"
    );
    assert_eq!(rig.hulls(rig.root), Some(1));

    // `selected_prims` names the part: its own `PhysicsCost`, 1.0f
    // (`resize-cells.txt:200`, `cost 3F800000`), and not the 0.103999 the
    // scale-dependent default answers for a part whose count came back empty.
    let named = rig.prims(&[child_uuid]);
    assert_eq!(named.physics, 1.0);
    assert_eq!(named.streaming, 1.0);
    assert_eq!(named.simulation, 1.0);

    // `selected_roots` names the group: the three getters summed over both parts
    // (`SceneObjectGroup.cs` 2757-2774), so the root's 1 and the child's 1 make
    // the 2 the pin answered.
    let summed = rig.roots(&[child_uuid]);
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
/// (`resize-cells.txt:200`, `hulls 1 ... cost 3F800000` = 1.0f), welded.
///
/// The two counts differing is what makes the rig able to refuse the wrong
/// source. A door that read the root's count for the child answers 4 + 4 = 8,
/// one that read the child's for the root answers 1 + 1 = 2, and the defect this
/// row replaces answers 4 + 0.103999, where 0.103999 is the scale-dependent
/// default at unit scale. Only "each part's own" answers 5.
#[test]
fn a_hollow_root_and_a_solid_child_price_five_between_them() {
    let rig = build_costs_rig(vec![linkset(true)]);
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

    let named = rig.prims(&[child_uuid]);
    assert_eq!(named.physics, 1.0);
    let from_root = rig.prims(&[root_uuid]);
    assert_eq!(from_root.physics, 4.0);

    let summed = rig.roots(&[child_uuid]);
    assert_eq!(summed.physics, 5.0);
    assert_eq!(summed.streaming, 2.0);
    assert_eq!(summed.simulation, 2.0);
}
