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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (HasMesh 1847-1854, UsesComplexCost 1869-1879, PhysicsCost 1881-1904,
//       StreamingCost 1906-1914, SimulationCost 1916-1927)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (GetResourcesCosts 2699-2755, GetSelectedCosts 2757-2774)
//   Source/OpenSim.Framework/ExtraPhysicsData.cs (PhysShapeType 30-37)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs (Copyright (c) 2026
// Legion Builds, Mozilla Public License 2.0) is a behavioural reference here
// and not a ported source: no code is taken from it, this file is not available
// under the MPL, and it carries no part of that notice. What the reference
// decides is what Ferroan's own engine record means — `ComplexityCount` 273 is
// `_hullCount` for a shape that is not `none`, `PhysicsCost` 276 is that count
// and `PhysicsCostIsShapeCount` 277 is true, so the count leaves
// `SceneObjectPart.PhysicsCost`'s read at 1894-1895 untouched — and
// `Physics::scene_prim_hull_count` answers the count Ferroan's engine stored
// beside the part's body, which the accessor below reads. Six ranges of the
// same file *are* ported, at crates/ferroan-physics/src/native.rs, whose header
// does carry the MPL notice; notice/q465b-adds-joltprim-stepacceleration.md
// records that one and this distinction.
//
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The build window's cost model (Q919): the six getters one part answers and
//! the two the group answers over its parts, which the three region-service
//! caps [`object-costs`](../../../ferroan-region/src/object_costs.rs) turn
//! into bytes.
//!
//! The pin's `PhysActor` is the physics module's actor for the part, and the
//! region's engine is Jolt, whose actor answers the count of collision shapes
//! it built and says so: `ComplexityCount` is `_hullCount` for a shape that is
//! not `none` (`JoltPrim.cs` 273), `PhysicsCost` is that count (276) and
//! `PhysicsCostIsShapeCount` is true (277), so the count leaves
//! `SceneObjectPart.PhysicsCost` untouched at 1894-1895 and the scale factor
//! at 1900-1901 is never reached for a part with an actor. The count is the
//! cook's, not the shape's: a hollow box that is physical cooks to a compound
//! of four cells and costs 4, the same hollow box that is not physical cooks
//! to a triangle mesh and costs 1, and a part whose shape is `none` costs 0
//! whatever it is. [docs/found/Q137.md](../../../../docs/found/Q137.md) and
//! [docs/found/Q181.md](../../../../docs/found/Q181.md) record those counts
//! off the pinned actor.
//!
//! Ferroan reaches the same number through the engine's own record. A part's
//! cook is stored beside its body, and
//! [`Physics::scene_prim_hull_count`](../../../ferroan_physics/src/thread.rs)
//! answers it by local id with `hulls` — `HullCount`, `JoltPrim.cs` 266 — for
//! every placed part, physical or not, because the engine builds a body for
//! both, and for a part its root has **welded**, whose entry the weld has taken
//! out of the part table while the pin keeps the part's actor
//! (`JoltPrim.cs` 2395-2405). `None` is the pin's null `PhysActor`: the part is
//! not placed, or the region runs no physics module, and the cost then falls to
//! the 0.1 the pin's own `else` at 1897-1898 stores. A read the engine's thread
//! **refused** is a third state and not one of those two — the engine holds no
//! body for the part as far as this read can tell — so it is not flattened into
//! `None`: every door below answers
//! [`TerrainError::Physics`](crate::TerrainError::Physics) and the caps turn it
//! into the 500 their own exception path already answers, where a cost invented
//! from the 0.1 default would report a Ferroan failure as a world answer. The
//! pin cannot reach that state, its actor being a field on the part, so the
//! split is Ferroan's own and [docs/found/Q919.md](../../../../docs/found/Q919.md)
//! records it.
//!
//! This is a different read from [`ObjectPart::physics_cost`], which takes a
//! stored-prim index and answers `Physics::shape_count` ("shapes a stored prim
//! adds"), the door Q181's recreate tests drive; nothing in the frame holds a
//! part-to-index map, so the local-id door is the one a caps read can reach.
//!
//! The group's two methods take the parts in the group's own order and sum in
//! that order, because the sums are `f32` and the pin adds them in the same
//! order: [`Self::selected_root_costs`] and
//! [`Self::selected_part_costs`] accumulate per requested id without
//! deduplicating, so a linkset whose two parts are both selected is counted
//! twice, which is the pin's own answer and the Firestorm guess its comment at
//! `BunchOfCaps.cs` 1874-1876 records.
//!
//! # Divergences
//!
//! - A refused engine read answers a 500 and not a cost. The pin has no such
//!   state: its actor is a field on the part, so `PhysicsCost` answers whatever
//!   the actor holds and the capability replies 200 with numbers. Ferroan's
//!   actor lives on another thread and can decline to answer, and the only
//!   faithful thing to do with a declined read is to say so — which is the same
//!   split Q530's mass and inertia reads took, and the same three states the
//!   module note above keeps apart.
//! - `UsesComplexCost` and `PhysicsCost` read the shape type as stored, as
//!   [docs/found/Q895.md](../../../../docs/found/Q895.md) records for the
//!   column the installer wrote: the pin's setter repairs a root's `none` to
//!   the default on the way in, and a stored 1 therefore reads as `prim` on a
//!   C# region and as `none` here, which moves both the complex-cost branch
//!   and the zero.

use super::*;

use std::collections::hash_map::Entry;

use crate::prim_appearance::SCULPT_MESH;
use crate::prim_flags::PHYSICS;

/// `PhysShapeType.none` (`ExtraPhysicsData.cs` 33): the value that makes
/// `PhysicsCost` answer 0 (1886-1887) and `UsesComplexCost` answer true
/// (1874-1876). `prim` is 0 (32) and `convex` is 2 (34); a shape that is
/// neither is read as stored, as the module note says.
const SHAPE_NONE: u8 = 1;

/// Which of `ResourceCostSelected`'s two lists a request named
/// (`BunchOfCaps.cs` 1870 and 1894): `selected_roots`, which the pin prices
/// per group through `GetGroupByPrim`, or `selected_prims`, which it prices per
/// part and its own comment at 1898-1900 says neither viewer uses. The pin's
/// `else if` keeps them apart, so a request naming both is priced as the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedList {
    /// `selected_roots`.
    Roots,
    /// `selected_prims`.
    Prims,
}

/// One part's five stored fields, the map `GetObjectPhysicsData` writes for
/// it (`BunchOfCaps.cs` 1496-1500): `PhysicsShapeType`, `Density`, `Friction`,
/// `Restitution` and `GravityMultiplier`, the last of which the part calls
/// `GravityModifier`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildPartPhysics {
    /// `PhysicsShapeType` (1496), a byte out of `PhysShapeType`.
    pub shape: u8,
    /// `Density` (1497).
    pub density: f32,
    /// `Friction` (1498).
    pub friction: f32,
    /// `Restitution` (1499).
    pub restitution: f32,
    /// `GravityMultiplier` (1500), the part's `GravityModifier`.
    pub gravity: f32,
}

/// `GetObjectPhysicsData`'s whole answer: one row per **requested** id, in the
/// request's own order, `Some` for an id the scene holds a part for and `None`
/// for an id it does not.
///
/// The row count and the entry count are different numbers and the bytes turn
/// on both. The pin's loop (1487) runs once per requested id, its
/// `if (obj != null)` (1492) decides only whether the entry is written, and the
/// stray `AddEndMap` (1504) sits inside the loop and one indent level short of
/// that `if`, so it closes a map for **every** requested id whether or not an
/// entry was written beside it ([TB99](../../../../docs/tranquillity-bugs/tb99-a-stray-end-map.md)).
/// A list of ids the scene holds none of therefore answers
/// `<llsd><map></map></llsd>` and not an empty map, and a list of two of which
/// one resolves answers one entry and two closes.
pub type BuildPartPhysicsRows = Vec<(Uuid, Option<BuildPartPhysics>)>;

/// The four numbers `GetObjectCost` writes for one requested id
/// (`BunchOfCaps.cs` 1549-1552): the group's resource and physics cost beside
/// the matched part's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildGroupCosts {
    /// `linked_set_resource_cost` (1549).
    pub linked_set_resource: f32,
    /// `resource_cost` (1550), the matched part's.
    pub resource: f32,
    /// `physics_cost` (1551), the matched part's.
    pub physics: f32,
    /// `linked_set_physics_cost` (1552).
    pub linked_set_physics: f32,
}

/// One root's parts, the two sums they add to, and the position of each of its
/// parts by uuid.
///
/// All three are built by **one walk per distinct root**, which is the work
/// bound [docs/limits/region.build-cost-ids.md](../../../../docs/limits/region.build-cost-ids.md)
/// states and the one Q919's sixth finding found broken: the sums are cached,
/// but the named part's own two numbers came from a scan of the group's parts
/// from the beginning for every requested id, so a request naming every part of
/// a linkset made a quadratic number of uuid comparisons over sums it had
/// already paid for. [`Self::index`] is what removes it.
struct RootCosts {
    parts: Vec<ObjectPart>,
    sums: Option<(f32, f32)>,
    /// Each part's position in [`Self::parts`] by uuid, keyed once and read in
    /// constant time per requested id. The **first** position wins a duplicate,
    /// which is what the scan it replaces answered.
    index: HashMap<Uuid, usize>,
}

impl RootCosts {
    /// One walk of the group's parts: the index, then the two sums
    /// [`group_sums`] makes over the same parts. A refused engine read fails the
    /// whole walk, because the sums are half of what it is for.
    fn walk(
        parts: Vec<ObjectPart>,
        physics: Option<&Physics>,
        cache: &mut HashMap<u32, Option<u32>>,
    ) -> Result<Self, TerrainError> {
        let mut index = HashMap::with_capacity(parts.len());
        for (position, part) in parts.iter().enumerate() {
            index.entry(part.uuid).or_insert(position);
        }
        let sums = group_sums(&parts, physics, cache)?;
        Ok(Self { parts, sums, index })
    }
}

/// The three sums `ResourceCostSelected` answers (`BunchOfCaps.cs` 1920-1922).
/// The default is the pin's `float phys=0; stream=0; simul=0;` at 1866-1868,
/// which is also what a request naming neither list answers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BuildSelectedCosts {
    /// `physics`.
    pub physics: f32,
    /// `streaming`.
    pub streaming: f32,
    /// `simulation`.
    pub simulation: f32,
}

/// The three costs of one part, resolved once per part and kept for the
/// request: the pin's getters are pure reads of the part and its actor, so a
/// part two requested ids walk answers the same three numbers, and the engine
/// is one channel hop away per lookup.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PartCosts {
    /// `SceneObjectPart.PhysicsCost` (1881-1904).
    physics: f32,
    /// `SceneObjectPart.StreamingCost` (1906-1914).
    streaming: f32,
    /// `SceneObjectPart.SimulationCost` (1916-1927).
    simulation: f32,
}

/// `SceneObjectPart.HasMesh` (1847-1854): the shape carries the mesh sculpt
/// type. Ferroan's shape holds no `SculptType` field of its own — the type
/// lives in the extra-params block, and [`extra_sculpt`] answers it only when
/// the sculpt entry is in use, which is the pin's own pairing: its
/// `PrimitiveBaseShape` writes `SculptType.None` where the entry is off
/// (`PrimitiveBaseShape.cs` 282). This is the predicate
/// [`number_of_sides`](crate::prim_appearance::number_of_sides) already reads.
fn has_mesh(part: &ObjectPart) -> bool {
    crate::xml::extra_sculpt(&part.shape.extra_params) == Some(SCULPT_MESH)
}

/// `SceneObjectPart.UsesComplexCost` (1869-1879): the shape is `none` or a
/// mesh, either of which the group's simple-cost branch cannot price.
fn uses_complex_cost(part: &ObjectPart) -> bool {
    part.physics_shape_type == SHAPE_NONE || has_mesh(part)
}

/// `SceneObjectPart.StreamingCost` (1906-1914). The pin's own body is the
/// constant, with the `PhysActor.StreamCost` read commented out at 1911 and
/// the question mark at 1912.
fn streaming_cost() -> f32 {
    1.0
}

/// `SceneObjectPart.SimulationCost` (1916-1927): 1 for a physical part, 0.5
/// for any other, scripts ignored as the comment at 1921 says.
fn simulation_cost(part: &ObjectPart) -> f32 {
    if part.flags & PHYSICS != 0 { 1.0 } else { 0.5 }
}

/// `SceneObjectPart.PhysicsCost` (1881-1904). `hulls` is the count the engine's
/// actor for this part reports, `None` the pin's null `PhysActor`, and it is a
/// thunk because 1886-1887's zero comes **before** the actor is read: a part of
/// shape `none` costs nothing whatever the engine holds, and asking the engine
/// for a part that cannot use the answer would let a refused read fail a group
/// whose price the pin computes without one.
fn physics_cost(
    part: &ObjectPart,
    hulls: impl FnOnce() -> Result<Option<u32>, TerrainError>,
) -> Result<f32, TerrainError> {
    if part.physics_shape_type == SHAPE_NONE {
        // 1886-1887: the zero comes before the actor is read, and it is the
        // same zero `JoltPrim.ComplexityCount` answers for a `none` shape
        // (273), so the two agree whatever the engine holds.
        return Ok(0.0);
    }
    if let Some(hulls) = hulls()? {
        // 1891-1896: `cost = pa.PhysicsCost` and `PhysicsCostIsShapeCount` is
        // true for Jolt (277), so the engine's count of collision shapes leaves
        // untouched — the comment at 1895 says "as it is" — and the scale
        // factor below is never reached for a part with an actor.
        return Ok(hulls as f32);
    }
    // 1897-1898: no actor, so the part's own default; 1900-1901 then scales it
    // when the Physics flag is set. `1.0f + 0.01333f * Scale.LengthSquared()`,
    // the comment at 1901 noting 0.01333 as 0.04/3. Every term is a float at
    // the pin, so the product and the sum are too.
    let mut cost = 0.1;
    if part.flags & PHYSICS != 0 {
        let squared = part.shape.scale.iter().map(|side| side * side).sum::<f32>();
        cost *= 1.0 + 0.01333 * squared;
    }
    Ok(cost)
}

/// The engine's actor count for one placed part **or one its root has welded**,
/// or `None` when the part has no actor: not placed, or no physics module. A
/// read the engine **refused** is [`TerrainError::Physics`] and not a `None`
/// here — the two states say different things about the part and only one of
/// them is an answer (the module note).
///
/// The read is [`Physics::scene_prim_hull_count`] and not
/// [`Physics::scene_prim_body_state`]: a weld takes the child out of the scene's
/// part table, so the body read answers `None` for it and the cost fell to the
/// scale-dependent default, which Q919's first finding measured against the pin.
/// The pin keeps the welded child's actor (`JoltPrim.cs` 2395-2405) and answers
/// its `ComplexityCount` (`JoltPrim.cs` 273), and the recording of that state is
/// `fixtures/jolt-record/resize-cells.txt` 199-200. The `none` zero at 273 is
/// **not** in this read: [`physics_cost`] applies it from the stored part ahead
/// of the actor, as 1886-1887 does, and does not call this at all for a part of
/// that shape.
///
/// `cache` keeps one answer per local id for the request, so a linkset walked
/// twice for two requested ids costs one hop. A refusal is **not** cached: it is
/// a state of the engine's thread and not of the part, and the part's own answer
/// is still unknown.
fn actor_hulls(
    cache: &mut HashMap<u32, Option<u32>>,
    physics: Option<&Physics>,
    local: u32,
) -> Result<Option<u32>, TerrainError> {
    if let Some(hulls) = cache.get(&local) {
        return Ok(*hulls);
    }
    let Some(engine) = physics else {
        return Ok(None);
    };
    let hulls = engine.scene_prim_hull_count(local)?;
    cache.insert(local, hulls);
    Ok(hulls)
}

/// The three costs of one part, read once and cached by local id.
fn part_costs(
    part: &ObjectPart,
    local: u32,
    physics: Option<&Physics>,
    cache: &mut HashMap<u32, Option<u32>>,
) -> Result<PartCosts, TerrainError> {
    Ok(PartCosts {
        physics: physics_cost(part, || actor_hulls(cache, physics, local))?,
        streaming: streaming_cost(),
        simulation: simulation_cost(part),
    })
}

/// The group's two accumulations (2726-2746), and `None` for the 2708-2718 test
/// that finds no part needing the complex price: 2709-2717 reads no actor, so
/// the engine is not touched when the group is simple.
///
/// The two numbers depend on the group's parts and not on which of them the
/// caller named, which is what lets [`Scene::build_costs`] walk a root once for
/// every id of that root the request names. The pin calls the whole method per
/// id (1545 inside the loop at 1533) and answers the same numbers.
fn group_sums(
    parts: &[ObjectPart],
    physics: Option<&Physics>,
    cache: &mut HashMap<u32, Option<u32>>,
) -> Result<Option<(f32, f32)>, TerrainError> {
    if !parts.iter().any(uses_complex_cost) {
        return Ok(None);
    }

    let mut linked_set_resource = 0.0;
    let mut linked_set_physics = 0.0;
    for part in parts {
        let (cost, phys) = largest_of_three(&part_costs(part, part.local_id, physics, cache)?);
        // 2738-2739, in that order and in the group's own order: the sums are
        // `f32` and the pin adds them in the same sequence.
        linked_set_physics += phys;
        linked_set_resource += cost;
    }
    Ok(Some((linked_set_resource, linked_set_physics)))
}

/// `SceneObjectGroup.GetResourcesCosts` (2699-2755) for the part `apart` names,
/// given the group's two sums already walked.
///
/// When the group is not complex the whole linkset answers 1 for both of the
/// part's numbers and the part count for both of the group's (2748-2754), the
/// count converted from the array's length to a float, so three parts read 3.
/// When one is, each part's resource cost is the largest of its three getters
/// and its physics cost is `PhysicsCost` alone — note that `tmpcost` is
/// reassigned at 2735 before the two accumulations at 2738-2739, so the group's
/// physics sum carries `PhysicsCost` and not the simulation cost the comparison
/// left there — and the part the caller named takes the two numbers of its own
/// iteration (2741-2745). A part that is not in the group leaves the two at the
/// 0 the initialisers at 2723-2724 stored.
fn group_costs(
    root: &RootCosts,
    apart: Option<&Uuid>,
    physics: Option<&Physics>,
    cache: &mut HashMap<u32, Option<u32>>,
) -> Result<BuildGroupCosts, TerrainError> {
    let Some((linked_set_resource, linked_set_physics)) = root.sums else {
        // 2748-2754: the part count converted to a float, so three parts read 3,
        // and the part's own two numbers the constant 1.
        let length = root.parts.len() as f32;
        return Ok(BuildGroupCosts {
            linked_set_resource: length,
            resource: 1.0,
            physics: 1.0,
            linked_set_physics: length,
        });
    };

    let (resource, physics) = named_part_costs(root, apart, physics, cache)?;
    Ok(BuildGroupCosts {
        linked_set_resource,
        resource,
        physics,
        linked_set_physics,
    })
}

/// The named part's two numbers out of the same chain (2741-2745), and the 0
/// the initialisers at 2723-2724 stored for an id the group does not hold or a
/// request that named no part.
///
/// The part is found through [`RootCosts::index`], built with the group, and not
/// by scanning: the scan was the quadratic term Q919's sixth finding measured,
/// and it answered the same part, the first of a duplicated uuid included.
fn named_part_costs(
    root: &RootCosts,
    apart: Option<&Uuid>,
    physics: Option<&Physics>,
    cache: &mut HashMap<u32, Option<u32>>,
) -> Result<(f32, f32), TerrainError> {
    let Some(want) = apart else {
        return Ok((0.0, 0.0));
    };
    let Some(&position) = root.index.get(want) else {
        return Ok((0.0, 0.0));
    };
    let Some(part) = root.parts.get(position) else {
        return Ok((0.0, 0.0));
    };
    Ok(largest_of_three(&part_costs(
        part,
        part.local_id,
        physics,
        cache,
    )?))
}

/// 2730-2736: the largest of the part's three getters, and `PhysicsCost` — the
/// value `tmpcost` holds once 2734 has reassigned it, which is what 2738
/// accumulates and not the simulation cost the comparison may have left there.
fn largest_of_three(costs: &PartCosts) -> (f32, f32) {
    let mut cost = costs.streaming;
    let mut tmpcost = costs.simulation;
    if tmpcost > cost {
        cost = tmpcost;
    }
    tmpcost = costs.physics;
    if tmpcost > cost {
        cost = tmpcost;
    }
    (cost, tmpcost)
}

/// `SceneObjectGroup.GetSelectedCosts` (2757-2774): the three getters summed
/// over every part of the group, in the group's order.
///
/// There is no complex-cost test above the loop, so **every** part's
/// `PhysicsCost` is read and with it its actor's count, whatever the group's
/// shapes. That is what makes [`Self::selected_root_costs`] and
/// [`Self::selected_part_costs`] reach the engine where [`Self::build_costs`]
/// does not for a simple group, and therefore the two doors a refused read fails
/// even on a linkset of plain boxes.
fn selected_costs(
    parts: &[ObjectPart],
    physics: Option<&Physics>,
    cache: &mut HashMap<u32, Option<u32>>,
) -> Result<BuildSelectedCosts, TerrainError> {
    let mut out = BuildSelectedCosts::default();
    for part in parts {
        let costs = part_costs(part, part.local_id, physics, cache)?;
        out.streaming += costs.streaming;
        out.simulation += costs.simulation;
        out.physics += costs.physics;
    }
    Ok(out)
}

impl Scene {
    /// `GetObjectPhysicsData`'s answer (`BunchOfCaps.cs` 1487-1505): one row per
    /// requested id, in the request's own order, `None` for an id the scene does
    /// not hold — the row the loop reaches without writing an entry, and the row
    /// the stray `AddEndMap` at 1504 still closes for.
    pub(super) fn build_physics_data(&self, ids: &[Uuid]) -> BuildPartPhysicsRows {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push((
                *id,
                self.live_part_for(*id).map(|part| BuildPartPhysics {
                    shape: part.physics_shape_type,
                    density: part.density,
                    friction: part.friction,
                    restitution: part.restitution,
                    gravity: part.gravity_modifier,
                }),
            ));
        }
        out
    }

    /// `GetObjectCost`'s answer (`BunchOfCaps.cs` 1541-1556): one entry per
    /// requested id whose part has a group, each carrying that group's four
    /// numbers with the requested part's own two of them. An id whose part the
    /// scene does not hold, and an id whose part has no group, contribute
    /// nothing — the pin's `grp != null` at 1541 — and a list where no id
    /// contributed is what its `haveone` answers with the nil-uuid row at
    /// 1558-1567.
    ///
    /// A refused engine read fails the whole list rather than one id's entry:
    /// [`RootCosts::walk`] answers [`TerrainError::Physics`] and so does this,
    /// which is the 500 the capability's own exception path already answers for a
    /// read that did not complete. A **simple** group reaches no engine read at
    /// all, because 2709-2717's branch reads no actor, so a worker that has
    /// stopped leaves those numbers alone exactly as the pin's null actor leaves
    /// them alone; [`Self::selected_part_costs`] is the door that reads one for
    /// every part whatever the group's shape.
    pub(super) fn build_costs(
        &self,
        physics: Option<&Physics>,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, BuildGroupCosts)>, TerrainError> {
        let mut cache = HashMap::new();
        // Each root's parts are walked once however many of them the request
        // names, because the group's two sums depend on the parts alone and the
        // only thing that differs between two ids of one group is which part is
        // named: [`RootCosts::walk`] runs per root and [`named_part_costs`] per
        // id, the second an index hit on the first. The pin calls the whole
        // method per id (1545 inside the loop at 1533) and answers the same
        // numbers.
        let mut groups: HashMap<u32, RootCosts> = HashMap::new();
        let mut out = Vec::new();
        for id in ids {
            let Some(local) = self.objects.local_of_uuid(*id) else {
                continue;
            };
            let Some(part) = self.objects.script_part(local) else {
                continue;
            };
            let Some(root) = self.objects.root_of_uuid(*id) else {
                continue;
            };
            if let Entry::Vacant(slot) = groups.entry(root) {
                let parts = self.live_group_parts(root).unwrap_or_default();
                slot.insert(RootCosts::walk(parts, physics, &mut cache)?);
            }
            let group = &groups[&root];
            out.push((
                *id,
                group_costs(group, Some(&part.uuid), physics, &mut cache)?,
            ));
        }
        Ok(out)
    }

    /// `ResourceCostSelected`'s `selected_roots` half (`BunchOfCaps.cs`
    /// 1870-1893): `GetGroupByPrim` per requested id, the group's
    /// `GetSelectedCosts` summed into the running three. A list naming two
    /// parts of one linkset names one group twice and sums it twice, as the
    /// pin does and as the comment at 1874-1876 says the viewers' answers are
    /// wrong for.
    ///
    /// Each distinct root is fetched and walked **once** for the request, and
    /// its three sums are added into the running total **once per requested id**
    /// — the two halves are different and only the first is a saving. The
    /// duplicate is the pin's answer and is kept; what the per-root cache
    /// removes is the fetch, [`Scene::live_group_parts`], which clones every
    /// part of the group, and the walk over those parts, which the request
    /// would otherwise repeat for every id naming them. A list of 16 384 ids
    /// inside `region.build-cost-ids` naming one part of a 10 000-part linkset
    /// therefore clones and walks 10 000 parts and not 163 840 000.
    ///
    /// Caching the sum and not re-walking changes no number. [`selected_costs`]
    /// is a pure function of the group's parts and of the engine's answer for
    /// each of them, and [`actor_hulls`] already caches that answer for the
    /// whole request, so the value the second id of a root would recompute is
    /// the value already held — bit for bit, the `f32` additions included, since
    /// they are the same additions over the same parts in the same order. What
    /// is **not** cached is the outer accumulation: a root's sum is added once
    /// per requested id and not once per distinct root, which would drop the
    /// duplicate and answer half. [`Self::build_costs`] caches the same way and
    /// for the same reason, its `RootCosts` holding the parts and the group's
    /// two sums while the named part's own two numbers stay per id.
    pub(super) fn selected_root_costs(
        &self,
        physics: Option<&Physics>,
        ids: &[Uuid],
    ) -> Result<BuildSelectedCosts, TerrainError> {
        let mut cache = HashMap::new();
        // Keyed by root and holding `None` for a root whose parts the scene will
        // not read, so a list of nothing but that root's ids does not fetch it
        // once per id either. A refused read is **not** entered: it fails the
        // whole request below, because a root's three sums are not a state this
        // scene holds and a half-built one is worse than none.
        let mut roots: HashMap<u32, Option<BuildSelectedCosts>> = HashMap::new();
        let mut out = BuildSelectedCosts::default();
        for id in ids {
            let Some(root) = self.objects.root_of_uuid(*id) else {
                continue;
            };
            if let Entry::Vacant(slot) = roots.entry(root) {
                let fetched = self
                    .live_group_parts(root)
                    .map(|parts| selected_costs(&parts, physics, &mut cache))
                    .transpose()?;
                slot.insert(fetched);
            }
            // The pin's `GetGroupByPrim` answering null, which 1877 skips.
            let Some(costs) = roots.get(&root).copied().flatten() else {
                continue;
            };
            out.physics += costs.physics;
            out.streaming += costs.streaming;
            out.simulation += costs.simulation;
        }
        Ok(out)
    }

    /// `ResourceCostSelected`'s `selected_prims` half (`BunchOfCaps.cs`
    /// 1894-1913): the part's three getters summed per requested id, a part the
    /// scene does not holding contributing nothing. The pin's own comment at
    /// 1898-1900 says neither viewer uses this list.
    ///
    /// A refused engine read fails the request and not one id's share of it.
    /// This is the door where that is most of the answer, because it reads an
    /// actor for every id it names and has no simple-group branch above the
    /// loop: before Q919's second finding a stopped worker priced every part at
    /// the null actor's 0.1 and the capability replied 200 with those numbers.
    pub(super) fn selected_part_costs(
        &self,
        physics: Option<&Physics>,
        ids: &[Uuid],
    ) -> Result<BuildSelectedCosts, TerrainError> {
        let mut cache = HashMap::new();
        let mut out = BuildSelectedCosts::default();
        for id in ids {
            let Some(local) = self.objects.local_of_uuid(*id) else {
                continue;
            };
            let Some(part) = self.objects.script_part(local) else {
                continue;
            };
            let costs = part_costs(&part, local, physics, &mut cache)?;
            out.physics += costs.physics;
            out.streaming += costs.streaming;
            out.simulation += costs.simulation;
        }
        Ok(out)
    }

    /// `Scene.GetSceneObjectPart(uuid)` (`Scene.cs` 5894, the resolution
    /// [`StoredScene::local_of_uuid`] documents) over the live part
    /// [`StoredScene::script_part`] reads: `None` for an id the scene does not
    /// hold, which is the pin's null and every handler's skip.
    fn live_part_for(&self, uuid: Uuid) -> Option<ObjectPart> {
        let local = self.objects.local_of_uuid(uuid)?;
        self.objects.script_part(local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `GetResourcesCosts` in one call, the two halves walked in sequence: what
    /// `Scene::build_costs` does per root and per id taken apart, and what the
    /// tests below price a single group against.
    /// Every caller below passes `physics: None`, so no engine is asked and no
    /// read can be refused. The two `expect`s are that invariant stated where it
    /// is relied on and not an error swallowed: the refused read is witnessed
    /// against a real worker in
    /// `crates/ferroan-scene/src/frame/tests/build_costs_worker.rs`, where a
    /// stopped one is drivable.
    fn resources_costs(
        parts: &[ObjectPart],
        apart: Option<&Uuid>,
        physics: Option<&Physics>,
        cache: &mut HashMap<u32, Option<u32>>,
    ) -> BuildGroupCosts {
        let root = RootCosts::walk(parts.to_vec(), physics, cache)
            .expect("no engine is passed, so no read can be refused");
        group_costs(&root, apart, physics, cache).expect("the same")
    }

    fn part(shape: u8, flags: u32, scale: [f32; 3]) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.physics_shape_type = shape;
        part.flags = flags;
        part.shape.scale = scale;
        part
    }

    fn group(mut parts: Vec<ObjectPart>) -> Vec<ObjectPart> {
        for (index, part) in parts.iter_mut().enumerate() {
            part.uuid = uuid::Uuid::from_u128(0x9190_0000 + index as u128);
            part.local_id = index as u32 + 1;
        }
        parts
    }

    /// `GetResourcesCosts`' simple branch (2748-2754): no part is complex, so
    /// the part's two numbers are 1 and both group numbers are the array's
    /// length converted to a float.
    #[test]
    fn a_group_with_no_complex_part_costs_its_length() {
        let parts = group(vec![part(0, 0, [1.0; 3]), part(0, 0, [2.0, 1.0, 1.0])]);
        let costs = resources_costs(&parts, Some(&parts[1].uuid), None, &mut HashMap::new());
        assert_eq!(costs.linked_set_resource, 2.0);
        assert_eq!(costs.linked_set_physics, 2.0);
        assert_eq!(costs.resource, 1.0);
        assert_eq!(costs.physics, 1.0);
    }

    /// `GetResourcesCosts`' complex branch (2720-2746): one `none` part makes
    /// the group complex, every part's resource cost is the largest of its
    /// three getters — and `StreamingCost` is 1, so it is at least 1 whatever
    /// the other two are — the group's physics sum carries `PhysicsCost` alone
    /// and not the simulation cost the comparison left in `tmpcost`, and the
    /// part the caller named takes the two numbers of its own iteration.
    #[test]
    fn a_complex_group_prices_each_part_and_sums_the_physics_costs() {
        let parts = group(vec![
            part(0, PHYSICS, [1.0; 3]),
            part(SHAPE_NONE, 0, [1.0; 3]),
        ]);
        let scaled = 0.1 * (1.0 + 0.01333 * 3.0);

        let first = resources_costs(&parts, Some(&parts[0].uuid), None, &mut HashMap::new());
        assert_eq!(first.linked_set_resource, 2.0);
        assert_eq!(first.linked_set_physics, scaled);
        assert_eq!(first.resource, 1.0);
        assert_eq!(first.physics, scaled);

        // The second part is the `none` one: its own physics cost is 0, its
        // simulation cost 0.5 and its streaming cost 1, so its resource cost is
        // still 1 and the group's sum is unchanged.
        let second = resources_costs(&parts, Some(&parts[1].uuid), None, &mut HashMap::new());
        assert_eq!(second.linked_set_resource, 2.0);
        assert_eq!(second.linked_set_physics, scaled);
        assert_eq!(second.resource, 1.0);
        assert_eq!(second.physics, 0.0);

        // An id the group does not hold leaves the part's two at the 0 the
        // initialisers stored (2723-2724) and the group's two at their sums.
        let absent = resources_costs(&parts, None, None, &mut HashMap::new());
        assert_eq!(absent.resource, 0.0);
        assert_eq!(absent.physics, 0.0);
        assert_eq!(absent.linked_set_resource, 2.0);
    }

    /// A mesh part is complex on its own (1874-1876), so a group of two boxes
    /// and a mesh leaves the simple branch and prices each part.
    #[test]
    fn a_mesh_part_alone_makes_the_group_complex() {
        let mut mesh = part(2, 0, [1.0; 3]);
        mesh.shape.extra_params =
            crate::prim_appearance::apply_extra(&[0], 0x30, true, &mesh_payload(SCULPT_MESH))
                .expect("a sculpt entry");
        let parts = group(vec![part(0, 0, [1.0; 3]), mesh]);
        let costs = resources_costs(&parts, Some(&parts[0].uuid), None, &mut HashMap::new());
        // The mesh is convex and not physical, so its physics cost is 0.1 and
        // its resource cost 1: the group's physics sum is 0.2, not the 2 the
        // simple branch would have answered.
        assert_eq!(costs.linked_set_physics, 0.2);
        assert_eq!(costs.linked_set_resource, 2.0);
    }

    /// [`RootCosts::index`] keeps the **first** position of a duplicated uuid and
    /// prices that part, which is what the scan it replaced answered: `find`
    /// stops at the first match. A stored group cannot hold two parts of one uuid
    /// — `StoredScene` keys its own index that way — so the test writes the
    /// duplicate to hold the rule where a scan leaves it unwritten. The third part
    /// is physical at scale 2, so its own physics cost is `0.1 * (1 + 0.01333 *
    /// 6)` and the first part's is the plain `0.1`: an index that kept the last
    /// position, or one that answered the group's sums instead of a part, reads
    /// the first figure and not the second.
    #[test]
    fn a_duplicated_uuid_prices_the_first_of_the_two_parts() {
        let mut parts = group(vec![
            part(0, 0, [1.0; 3]),
            part(SHAPE_NONE, 0, [1.0; 3]),
            part(0, PHYSICS, [2.0, 1.0, 1.0]),
        ]);
        parts[2].uuid = parts[0].uuid;
        let third = 0.1 * (1.0 + 0.01333 * 6.0);

        let costs = resources_costs(&parts, Some(&parts[0].uuid), None, &mut HashMap::new());
        assert_eq!(costs.resource, 1.0);
        assert_eq!(costs.physics, 0.1);
        // The group's two sums run over all three parts, index or no index, and
        // the group is complex because the second part is `none`.
        assert_eq!(costs.linked_set_physics, 0.1 + third);
        assert_eq!(costs.linked_set_resource, 3.0);
    }

    /// `GetSelectedCosts` (2757-2774): the three getters summed over every part
    /// in the group's order.
    #[test]
    fn the_selected_costs_sum_the_three_getters_over_the_group() {
        let parts = group(vec![part(0, 0, [1.0; 3]), part(0, PHYSICS, [1.0; 3])]);
        let costs = selected_costs(&parts, None, &mut HashMap::new())
            .expect("no engine is passed, so no read can be refused");
        assert_eq!(costs.streaming, 2.0);
        // 0.5 for the part that is not physical and 1 for the one that is.
        assert_eq!(costs.simulation, 1.5);
        // Both are 0.1 with no actor: the second is physical, but the scale
        // factor belongs to the branch a missing actor does not reach when the
        // part is not physical, and here it does — 0.1 * (1 + 0.01333 * 3).
        assert_eq!(costs.physics, 0.1 + 0.1 * (1.0 + 0.01333 * 3.0));
    }

    /// `PhysicsCost`'s four branches: the `none` zero ahead of the actor read,
    /// the engine's count taken as it is, the 0.1 default, and the scale factor
    /// the default takes only for a physical part.
    #[test]
    fn the_physics_cost_takes_the_four_branches_in_the_pins_order() {
        let unit = [1.0, 1.0, 1.0];
        assert_eq!(cost(SHAPE_NONE, PHYSICS, unit, Some(4)), 0.0);
        assert_eq!(cost(SHAPE_NONE, 0, unit, None), 0.0);
        // The count leaves untouched, and a physical part's scale factor does
        // not reach it: 4 is 4 and not 4 * 1.04.
        assert_eq!(cost(0, PHYSICS, unit, Some(4)), 4.0);
        assert_eq!(cost(2, 0, [2.0, 2.0, 2.0], Some(1)), 1.0);
        assert_eq!(cost(0, 0, unit, None), 0.1);
        let expected = 0.1 * (1.0 + 0.01333 * 3.0);
        assert_eq!(cost(0, PHYSICS, unit, None), expected);
        // A physical part at a scale that is not unit reads the factor, and a
        // non-physical one reads the plain 0.1 whatever its scale.
        let big = [3.0, 4.0, 0.0];
        assert_eq!(cost(0, PHYSICS, big, None), 0.1 * (1.0 + 0.01333 * 25.0));
        assert_eq!(cost(0, 0, big, None), 0.1);
    }

    /// `PhysicsCost`'s branches over one supplied hull count. No worker is
    /// started in this module, so the thunk is the only thing that varies and the
    /// four branches are the four answers it can give.
    fn cost(shape: u8, flags: u32, scale: [f32; 3], hulls: Option<u32>) -> f32 {
        physics_cost(&part(shape, flags, scale), || Ok(hulls))
            .expect("a thunk that answers cannot refuse")
    }

    /// 1886-1887's zero comes **ahead** of the actor read, so a `none` part never
    /// asks the engine and a part that is not `none` always does. The thunk here
    /// is a worker that declined, and the two arms below are the same state
    /// `a_refused_read_fails_the_request_and_a_part_with_no_actor_does_not` drives
    /// against a real one: the first answers 0 and the second fails.
    ///
    /// Without this the laziness would be unwitnessed at the unit level, and a
    /// reader could take the refusal in that test for "any complex group" rather
    /// than for "a part whose actor is read".
    #[test]
    fn a_none_shape_costs_zero_without_asking_the_engine() {
        let declined = || -> Result<Option<u32>, TerrainError> {
            Err(TerrainError::Physics(
                ferroan_physics::NativeError::Refused(ferroan_physics::Refusal::Stopped),
            ))
        };
        assert!(
            physics_cost(&part(SHAPE_NONE, PHYSICS, [1.0; 3]), declined).is_ok(),
            "a `none` part asked the engine, whose zero 1886-1887 puts ahead of \
             the actor read"
        );
        assert!(
            physics_cost(&part(0, PHYSICS, [1.0; 3]), declined).is_err(),
            "a part that is not `none` did not ask the engine for its actor"
        );
    }

    /// `SimulationCost` and `StreamingCost`: the constant, and the physics bit
    /// alone.
    #[test]
    fn the_streaming_and_simulation_costs_read_the_physics_bit() {
        assert_eq!(streaming_cost(), 1.0);
        assert_eq!(simulation_cost(&part(0, 0, [1.0; 3])), 0.5);
        assert_eq!(simulation_cost(&part(0, PHYSICS, [1.0; 3])), 1.0);
    }

    /// `UsesComplexCost`: `none` or a mesh, and nothing else.
    #[test]
    fn a_none_shape_and_a_mesh_are_the_complex_ones() {
        assert!(uses_complex_cost(&part(SHAPE_NONE, 0, [1.0; 3])));
        assert!(!uses_complex_cost(&part(0, 0, [1.0; 3])));
        assert!(!uses_complex_cost(&part(2, 0, [1.0; 3])));
        let mut mesh = part(0, 0, [1.0; 3]);
        mesh.shape.extra_params =
            crate::prim_appearance::apply_extra(&[0], 0x30, true, &mesh_payload(5))
                .expect("a sculpt entry");
        assert!(has_mesh(&mesh));
        assert!(uses_complex_cost(&mesh));
        // The mesh's own shape type is `convex` once the pin's setter has run,
        // and the mesh alone is what makes the cost complex.
        let mut convex = part(2, 0, [1.0; 3]);
        convex.shape.extra_params = mesh.shape.extra_params.clone();
        assert!(uses_complex_cost(&convex));
    }

    fn mesh_payload(kind: u8) -> Vec<u8> {
        let mut payload = [0u8; 17];
        payload[16] = kind;
        payload.to_vec()
    }
}
