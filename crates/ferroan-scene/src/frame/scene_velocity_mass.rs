// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//! Q465 (P4.G8.2): the velocity and mass readouts — the nine calls the row
//! names, the guards each one runs, and the two writes that move a body.
//!
//! This module is the frame's half of the row, per the busy-file rule:
//! [`crate::frame`] carries only the `mod` line, the nine dispatch arms in
//! name order and the `mod tests` line, and no body of one lives there.
//!
//! The pin's nine bodies are `LSLSystemAPI.cs` 2115-2122 (`llGetVel`),
//! 2139 (`llGetOmega`), 2144-2148 (`llGetCenterOfMass`), 2372-2379
//! (`llGetMass`), 2381 (`llGetMassMKS`), 2389-2399 (`llGetObjectMass`),
//! 2669-2673 (`llSetAngularVelocity`), 2675-2679 (`llSetVelocity`) and 17493
//! (`llGetEnergy`) at Pin10 7dbaf74dd6. The group side is
//! `SceneObjectGroup.Velocity` 2019-2024, `GetMass` 6504-6512 and
//! `GetCenterOfMass` 6515-6545; the part side is `SceneObjectPart.Velocity`
//! 1046-1073, `AngularVelocity` 1097-1121, `SetVelocity` 2241-2263,
//! `SetAngularVelocity` 2266-2288, `GetMass` 2712-2716, `GetCenterOfMass`
//! 2718-2725 and `GetPartCenterOfMass` 2727-2731.
//!
//! `llGetAccel` (`LSLSystemAPI.cs` 2128-2133) is **Q465b's** and this row
//! does not bind it: id 46501 stays free for it. What Q465b's first half
//! landed is the primitive under it — `ScenePrimState.acceleration`, drained
//! per step by `RegionScene::drain_accelerations` in `ferroan-physics` — so a
//! handler now has a body's acceleration to read. The stored
//! `ObjectPart.acceleration` (`objects.rs` 202) is still written only by the
//! archive and store loaders and read only by the outbound encoders, and the
//! pin's own Jolt actor still answers `Vector3.Zero` from a setter that
//! discards its argument (`JoltPrim.cs` 1991). The binding, the three gates
//! and the recording are the row's next part.
//!
//! The three attachment branches — `llGetVel`'s and `llGetMass`'s wearer
//! read and `llGetObjectMass`'s presence arm — are **Q465a's**, with the
//! avatar's mass. Ferroan models no wearer: `SceneObjectGroup.AttachedAvatar`
//! has no field here, so an attachment answers the pin's own
//! null-presence fallback — `Vector3.Zero` from `llGetVel` and `0` from
//! `llGetMass` — and `llGetObjectMass` of a key that names no part answers
//! the pin's `sp == null` `0`. Each handler says so at its own branch.
//!
//! ## The worker and the stored cache
//!
//! The pin's two motion getters read the part's `m_velocity` and
//! `m_angularVelocity` caches and refresh each from its actor only while
//! `actor.IsPhysical` (`SceneObjectPart.cs` 1050-1058 and 1101-1106).
//! Ferroan's actor is the physics worker's body; its existence is the addressed
//! part's own admission and its physical bit the **group root's** stored
//! `PrimFlags.Physics`, the number `ApplyPhysics` hands every member of a
//! linkset (`SceneObjectGroup.cs` 3163-3178). [`Scene::motion`] therefore reads
//! the worker only while one holds the part **and** the group is physical, and
//! answers the stored cache otherwise — the same two sources the pin's two halves
//! read, in the same order, and the reason a static prim's scripted spin survives
//! a read instead of answering the rest of a body that never moved.
//!
//! The worker's two silences are not the same thing and every read of this
//! module keeps them apart. A worker holding no body for a part is the pin's
//! `actor == null`, and the stored cache — or the pin's zero, for a mass — is
//! the answer. A worker that cannot be asked at all is a Ferroan failure with
//! no C# equivalent, and [`worker_silence`] turns it into the failure the call
//! dies as, as Q530's inertia read does; the three reads that walk the group
//! (`scene_get_mass`, `scene_get_center_of_mass` and `scene_get_object_mass`)
//! reach the worker through [`Scene::group_states`] and the two motion reads
//! through [`Scene::motion`], and all five propagate rather than fall back.
//!
//! Mass is the one reading with no stored source. `SceneObjectPart.GetMass`
//! is `pa is null ? 0 : pa.Mass` and a Ferroan part carries no mass column:
//! its mass is Jolt's own body mass, computed from the part's shape and its
//! `Density` (`stored_scene.rs`'s `physics_prims` handing
//! [`ferroan_physics::PrimDynamics`] to the worker). With no worker every
//! part answers the pin's `pa is null` zero, which is what a recording
//! harness holds — the oracle runs no live physics — and the worker's
//! magnitude is proved beside the recording, by the Jolt tests in
//! `frame/tests/velocity_mass_worker.rs`, not by it.
//!
//! [`ferroan_physics::PrimDynamics`]: ferroan_physics::PrimDynamics

use super::*;

impl Scene {
    // ── The nine Q465 readouts and writes ──────────────────────────────────

    /// `llGetVel` (`LSLSystemAPI.cs` 2115-2122): a null host answers
    /// `Vector3.Zero`, a worn group routes on to the wearer's
    /// `ScenePresence.GetWorldVelocity` with the pin's own `?? Vector3.Zero`
    /// behind it, and an unworn one answers `m_host.Velocity` — the part the
    /// script is in, **not** the group's root, which is the one place this
    /// row's three motion reads differ in scope (`llGetOmega` redirects to
    /// the root and `llGetCenterOfMass` and `llGetMass` describe the group).
    ///
    /// The attachment branch is Q465a's and Ferroan models no wearer, so a
    /// worn group answers the pin's fallback zero here: `World` is null in
    /// the pin's own expression when no scene runs, and the `?.` chain
    /// answers null into `?? Vector3.Zero` when the wearer is absent.
    pub(super) fn scene_get_vel(&self, call: &SceneCall, physics: Option<&Physics>) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return zero;
        };
        if facts.attachment {
            // Q465a: the wearer's `GetWorldVelocity`
            // (`ScenePresence.cs` 1078-1086). No wearer is modelled, so the
            // pin's null-presence fallback is the whole of this branch.
            return zero;
        }
        match self.motion(physics, local_id) {
            Ok((linear, _)) => SceneAnswer::Value(SceneValue::Vector(linear)),
            Err(error) => worker_silence("llGetVel", error),
        }
    }

    /// `llGetOmega` (`LSLSystemAPI.cs` 2139):
    /// `m_host?.ParentGroup?.RootPart.AngularVelocity ?? Vector3.Zero`. The
    /// null host and the null group both answer zero, and the read is the
    /// **root's** — the pin's `AngularVelocity` getter refreshes its cache
    /// only while `ParentGroup.RootPart == this` (`SceneObjectPart.cs`
    /// 1101-1109), so a child's own spin is never what this answers. The
    /// pin carries no attachment branch here, and none is added: a worn
    /// group's root is the attachment itself.
    pub(super) fn scene_get_omega(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return zero;
        };
        match self.motion(physics, facts.root_local_id) {
            Ok((_, angular)) => SceneAnswer::Value(SceneValue::Vector(angular)),
            Err(error) => worker_silence("llGetOmega", error),
        }
    }

    /// `llGetMass` (`LSLSystemAPI.cs` 2372-2379): a null group answers `0`,
    /// a worn group the wearer's `ScenePresence.GetMass` with the pin's own
    /// `?? 0` behind it, and an unworn one `group.GetMass()` —
    /// `SceneObjectGroup.cs` 6504-6512, the sum of every part's `GetMass`
    /// over `m_parts.GetArray()`. The sum is the group's, so a script in a
    /// child answers the whole object's mass and not its own.
    ///
    /// The wearer branch is Q465a's; with no wearer modelled a worn group
    /// answers the pin's `0`.
    pub(super) fn scene_get_mass(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Float(0.0));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return zero;
        };
        if facts.attachment {
            return zero;
        }
        match self.group_states(physics, local_id) {
            Ok(states) => match self.group_mass(local_id, &states) {
                Some(mass) => SceneAnswer::Value(SceneValue::Float(mass)),
                None => zero,
            },
            Err(error) => worker_silence("llGetMass", error),
        }
    }

    /// `llGetMassMKS` (`LSLSystemAPI.cs` 2381): `100f * llGetMass()`, and
    /// nothing of its own. The pin's `iwGetObjectMassMKS` (2388) is the same
    /// hundred over `llGetObjectMass`, and no binding here carries it.
    pub(super) fn scene_get_mass_mks(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let answer = self.scene_get_mass(call, physics);
        let SceneAnswer::Value(SceneValue::Float(mass)) = answer else {
            return answer;
        };
        SceneAnswer::Value(SceneValue::Float(100.0 * mass))
    }

    /// `llGetEnergy` (`LSLSystemAPI.cs` 17493): `=> 1.0f;` with the pin's
    /// own comment "Halcyon: always 1.0". It reads no host, no velocity and
    /// no mass, and the pin's known-defects table records it as a function
    /// that always answers 1.0 (`Docs/PhloxKnownDefects.md` 872). Ferroan
    /// reproduces the constant rather than computing kinetic energy: a
    /// computed answer would diverge from the pin on every call, and the
    /// recording carries the constant beside a moving body so the two cannot
    /// be confused.
    pub(super) fn scene_get_energy(&self, _call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Float(1.0))
    }

    /// `llGetCenterOfMass` (`LSLSystemAPI.cs` 2144-2148): a null group
    /// answers `Vector3.Zero` and an unworn one
    /// `ParentGroup.GetCenterOfMass()` — `SceneObjectGroup.cs` 6515-6545,
    /// which answers an **absolute** region-coordinate centre. That is not
    /// [`Scene::scene_get_inertia_data`]'s centre: `GetInertiaData`
    /// (6547-6569) subtracts the group position and turns the result by the
    /// conjugate of the root rotation, and neither step belongs here.
    ///
    /// The pin has no attachment branch on this call, so a worn group answers
    /// its own group's centre.
    pub(super) fn scene_get_center_of_mass(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        match self.group_states(physics, local_id) {
            Ok(states) => match self.group_center_of_mass(local_id, &states) {
                Some(center) => SceneAnswer::Value(SceneValue::Vector(center)),
                None => zero,
            },
            Err(error) => worker_silence("llGetCenterOfMass", error),
        }
    }

    /// `llGetObjectMass(string id)` (`LSLSystemAPI.cs` 2389-2399): a key
    /// `UUID.TryParse` refuses answers `0`; a key that names a part answers
    /// that part's `ParentGroup.GetMass()`, so any member of a linkset
    /// answers the whole object's mass; a key that names a presence answers
    /// `0.01` for a child agent and otherwise its
    /// `ScenePresence.GetMass` (`ScenePresence.cs` 6281-6291); a key that
    /// names neither answers `0`.
    ///
    /// The presence arm is Q465a's with the avatar's mass, so this row
    /// answers the pin's `sp == null` zero for a key that names no part. The
    /// argument is bounded as every key argument is: the shim reads the text
    /// into the scene arena and frees it after the call, and the key itself
    /// is one UUID. [`crate::omv_uuid_parsed`] is the pin's `TryParse` split
    /// from its nil collapse, so an unparseable key and an explicit zero key
    /// are told apart here as they are in the pin — both answer zero, for
    /// different reasons, and the recording carries both.
    pub(super) fn scene_get_object_mass(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Float(0.0));
        let Some(key) = call.args.texts.first() else {
            // The pin's `llGetObjectMass()` with no argument does not compile
            // to a call; a binding that arrives without its key is a Ferroan
            // failure and the call dies as one.
            return SceneAnswer::Failed("llGetObjectMass arrived without its key".into());
        };
        let Ok(text) = std::str::from_utf8(key) else {
            // The shim hands the argument over as the bytes the script's text
            // argument held. The pin's `UUID.TryParse` reads a string, and no
            // byte sequence outside UTF-8 is one of its grammars, so the
            // unparseable arm is the answer here too.
            return zero;
        };
        let Some(key) = crate::omv_uuid_parsed(text) else {
            return zero;
        };
        let Some(local_id) = self.objects.local_id_of_uuid(key) else {
            // The pin's `World?.GetScenePresence(key) == null` arm. A presence
            // is Q465a's, so a key naming neither a part nor a person answers
            // the pin's `0` here.
            return zero;
        };
        // The worker's two silences stay apart as they do in `Scene::motion`: a
        // worker holding no body for a part is that part answering the pin's
        // zero to the sum, while a worker that cannot be asked at all is a
        // Ferroan failure and not a mass. The four arms above are the pin's own
        // zeros and stay world answers.
        match self.group_states(physics, local_id) {
            Ok(states) => match self.group_mass(local_id, &states) {
                Some(mass) => SceneAnswer::Value(SceneValue::Float(mass)),
                None => zero,
            },
            Err(error) => worker_silence("llGetObjectMass", error),
        }
    }

    /// `llSetAngularVelocity(Vector3 force, int local)`
    /// (`LSLSystemAPI.cs` 2669-2673): `m_host.ParentGroup.RootPart
    /// .SetAngularVelocity(force, local != 0)`, and nothing else.
    /// [`Scene::scene_set_spin`] carries the body both this and
    /// `llSetVelocity` share.
    pub(super) fn scene_set_angular_velocity(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        self.scene_set_spin(call, physics, true)
    }

    /// `llSetVelocity(Vector3 force, int local)`
    /// (`LSLSystemAPI.cs` 2675-2679): `m_host.ParentGroup.RootPart
    /// .SetVelocity(force, local != 0)`, and nothing else. The call does not
    /// make the prim physical — the pin's guard refuses a root with no
    /// physical actor and stores nothing — so a non-physical object's call is
    /// inert, as the pin's is.
    pub(super) fn scene_set_velocity(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        self.scene_set_spin(call, physics, false)
    }

    // ── The body the two writes share ──────────────────────────────────────

    /// `SceneObjectPart.SetVelocity` (`SceneObjectPart.cs` 2241-2263) and
    /// `SetAngularVelocity` (2266-2288), which are the same body twice over
    /// but for the field each lands on: the group's `Velocity`, which is the
    /// root's (`SceneObjectGroup.cs` 2019-2024), and the root's
    /// `AngularVelocity` directly.
    ///
    /// The pin's four guards run in this order and each answers the binding's
    /// void, its `return` being nothing a caller can see; the turn that
    /// follows them is a step and not a guard:
    ///
    /// 1. a null, deleted or in-transit group (2243-2244). Ferroan's store
    ///    holds no in-transit group and a deleted part is hidden, so
    ///    [`StoredScene::describe`] answering nothing is the whole of it. The
    ///    arm beside it covers a root whose own part cannot be described.
    /// 2. a worn group (2246-2247), "don't work on attachments (for now ??)"
    ///    in the pin's own comment. Q465a's, and inert here as it is there.
    /// 3. a vehicle root (2251-2252), "don't mess with vehicles":
    ///    `root.VehicleType != (int)Vehicle.TYPE_NONE`. Ferroan's stored part
    ///    carries the vehicle as [`crate::objects::ObjectPart::vehicle`],
    ///    whose `kind` is that `VehicleType`, so a `Some` with a non-zero
    ///    kind is the pin's refusal.
    /// 4. the root's actor absent or not physical (2254-2257). This is the
    ///    one guard of the row's that reads `IsPhysical` and not merely
    ///    `PhysActor != null` — Q466a's three move and hover families read
    ///    the actor alone — so Ferroan reads the stored `PrimFlags.Physics`
    ///    bit beside [`StoredScene::holds_actor`], the admission test the
    ///    pin's `PhysActor != null` is.
    ///
    /// Then the local-frame turn (2259-2260): `pAngVel *= GetWorldRotation()`
    /// of the part the setter was called on. `llSetVelocity` and
    /// `llSetAngularVelocity` redirect to `ParentGroup.RootPart`
    /// (`LSLSystemAPI.cs` 2672, 2678), so that part **is** the root and a
    /// child script's ask turns by the root's rotation and not its own. A
    /// local turn that finds no rotation in either source answers the void
    /// and stores nothing.
    ///
    /// Two arms of this body answer a failure and not the void, and neither
    /// stores: [`gone_host`], for a call whose owner names no live part in
    /// the store — not the pin's null host, which both write bodies answer by
    /// returning at `LSLSystemAPI.cs` 2671 and 2677 — and the call's missing
    /// vector argument, which the pin's LSL signature always carries.
    ///
    /// What lands is the root's motion, through the part setter the pin's own
    /// assignment reaches (`SceneObjectPart.Velocity` 1062-1072,
    /// `AngularVelocity` 1108-1120): a value with a NaN or an infinite
    /// component is replaced by `Vector3.Zero` — the pin's
    /// `Util.IsNanOrInfinity` arm, not a refusal — the cache takes that value,
    /// and the actor is written only while it is physical and, for the spin,
    /// the part is the root. Ferroan normalises once, before either half, so
    /// the worker is never handed a value it would refuse: its linear seam
    /// only notes a refusal (`native.rs`'s `set_prim_linear`) while its
    /// angular seam reports `physics.prim-finite`, and the pin has no such
    /// report to reproduce.
    ///
    /// A landing writes **both** fields, as the pin's own setter does. The
    /// worker's seam commands the body Jolt steps and [`Scene::store_motion`]
    /// takes the same value into the part's cache, so a reader that does not go
    /// through the worker — `llGetObjectDetails`' `OBJECT_VELOCITY` arm
    /// (`LSLSystemAPI.cs` 11447, over `part.Velocity`) — reads the number the
    /// body has and not the zero the part was placed with. A worker holding no
    /// body for the root is the actor guard's own `pa == null` arm arriving
    /// late, and the pin answers it by returning **before** either assignment
    /// (2256, 2281), so nothing is stored and the cache stays as it was. With no
    /// worker at all the stored part's own field takes the value, which is the
    /// cache the pin's getter would have refreshed from that actor.
    fn scene_set_spin(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
        angular: bool,
    ) -> SceneAnswer {
        let name = if angular {
            "llSetAngularVelocity"
        } else {
            "llSetVelocity"
        };
        let nothing = SceneAnswer::Value(SceneValue::Void);
        // A gone host is a Ferroan state and not the pin's null host, which
        // both write bodies answer by returning (2671, 2677).
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone_host(name);
        };
        let Some(facts) = self.objects.describe(host) else {
            return nothing;
        };
        if facts.attachment {
            return nothing;
        }
        let root = facts.root_local_id;
        let Some(root_part) = self.objects.script_part(root) else {
            return nothing;
        };
        // The pin refuses on `root.VehicleType` (2251, 2276), and that is the
        // property over `m_vehicleParams` (`SceneObjectPart.cs` 3861-3872), not
        // a column of the loaded record: `llSetVehicleType` writes it through
        // [`StoredScene::set_vehicle`], which for a part that was never rezzed
        // puts the store on the runtime overlay (`stored_scene.rs` 4623-4638).
        // [`StoredScene::script_part`] resolves the live runtime part and the
        // admitted snapshot and **not** that overlay, so reading the vehicle off
        // the part it returns misses a script's own `llSetVehicleType` after a
        // region load — exactly the state the guard exists for. The read goes
        // through [`StoredScene::part_vehicle`] (4596-4612), which resolves all
        // three: the live part, the overlay, then the snapshot. `None` there is
        // a hidden or unknown part and `script_part` above has already answered
        // for it; `Some(None)` is the pin's `m_vehicleParams == null`, which is
        // `(int)Vehicle.TYPE_NONE` and not a refusal.
        if self
            .objects
            .part_vehicle(root)
            .flatten()
            .is_some_and(|vehicle| vehicle.kind != 0)
        {
            return nothing;
        }
        if !self.objects.holds_actor(root) || root_part.flags & crate::prim_flags::PHYSICS == 0 {
            return nothing;
        }
        let Some(&force) = call.args.vectors.first() else {
            return SceneAnswer::Failed(format!("{name} arrived without its vector").into());
        };
        let local = call.args.ints.first().copied().unwrap_or(0) != 0;
        let force = if local {
            // `pVel *= GetWorldRotation()` (2259-2260), turned by the `Vector3
            // * Quaternion` matrix form `obb::rotate_vec` transcribes, the
            // same one `AbsolutePosition`'s child offset goes through.
            // `GetWorldRotation` of a root is `RotationOffset` (2760-2765),
            // whose getter answers the **live** actor orientation while a
            // physical root has one (997-1010) rather than the rotation the
            // part was rezzed with, so the worker's own orientation is read
            // first and the stored part's stands in where no worker reports
            // the body.
            // A worker that cannot be asked is a Ferroan failure here too, and
            // not a licence to turn the body by the stored rotation: under a
            // full request queue the read can fail while the write below
            // succeeds, and the pin would have turned by the live actor.
            let rotation = match physics {
                Some(physics) => match physics.scene_prim_state(root) {
                    Ok(Some(state)) => Some(state.rotation),
                    Ok(None) => None,
                    Err(error) => return worker_silence(name, error),
                },
                None => None,
            }
            .or_else(|| self.objects.part_pose(root).map(|pose| pose.world_rotation));
            let Some(rotation) = rotation else {
                return nothing;
            };
            crate::obb::rotate_vec(force, rotation)
        } else {
            force
        };
        // `Util.IsNanOrInfinity` (1064-1067, 1110-1113): the pin stores zero
        // for a non-finite component rather than refusing the call.
        let force = normalise_motion(force);
        if let Some(physics) = physics {
            let written = if angular {
                physics.set_scene_prim_angular(root, force)
            } else {
                physics.set_scene_prim_linear(root, force)
            };
            match written {
                // The pin's part setter assigns the cache and **then** writes
                // the actor (`Velocity` 1062-1072, `AngularVelocity`
                // 1108-1120), and `SetVelocity` reaches it through
                // `ParentGroup.Velocity` (2262) while `SetAngularVelocity`
                // reaches the root directly (2287). Both fields therefore take
                // the value on a landing, and a reader that does not go through
                // the worker — `llGetObjectDetails`' `OBJECT_VELOCITY` arm
                // (`LSLSystemAPI.cs` 11447, over `part.Velocity`) — reads the
                // same number the body now has instead of the zero the part was
                // placed with.
                Ok(true) => {
                    let _ = self.store_motion(root, angular, &force);
                }
                Ok(false) => {
                    // The worker holds no body for the root. That is the pin's
                    // `pa == null` arm of the actor guard (2256, 2281), and the
                    // guard's `return` comes **before** `ParentGroup.Velocity =
                    // pVel` (2262) and `root.AngularVelocity = pAngVel` (2287),
                    // so neither field changes and the cache a later read
                    // answers is the one the part was placed with. A placement
                    // shortfall can leave an admitted root with no body
                    // (`frame/run.rs` 183), and this is that arm: the write is
                    // refused with the existing cache intact rather than
                    // landing in a field nothing will ever serve.
                }
                Err(error) => return worker_silence(name, error),
            }
        } else {
            let _ = self.store_motion(root, angular, &force);
        }
        nothing
    }

    /// The stored half of the pin's part setter: `m_velocity` and
    /// `m_angularVelocity`, the two caches the getters at
    /// `SceneObjectPart.cs` 1046-1073 and 1097-1121 serve. The pin's setter
    /// assigns the cache before it reaches the actor and marks the group
    /// nothing and schedules nothing, so the edit carries `(0, false, false)`
    /// as Q480d's three plain part writes do.
    fn store_motion(&self, root: u32, angular: bool, force: &[f32; 3]) -> bool {
        let edit = if angular {
            ScriptFieldEdit::AngularVelocity { angular: *force }
        } else {
            ScriptFieldEdit::Velocity { velocity: *force }
        };
        let effect = self.objects.apply_script_field(root, &edit);
        self.offer_script_effect(&effect);
        true
    }

    // ── The reads' two sources ─────────────────────────────────────────────

    /// One part's motion as the pin's two getters answer it: the worker's
    /// body readout while a worker holds the part, and the stored cache
    /// otherwise. [`ferroan_physics::ScenePrimState::velocity`] and
    /// `angular` are the actor's own caches, refilled from
    /// `JPH_BodyInterface_GetLinearVelocity` and `GetAngularVelocity` on every
    /// drain (`native.rs`'s `with_body`), so a value a write set a moment ago
    /// reads back without a heartbeat — and a static body answers the motion
    /// it was placed with, which is the pin's `m_velocity` for a part whose
    /// actor is not physical.
    ///
    /// The worker's two silences are not the same and this keeps them apart as
    /// [`Scene::group_states`] does. `Ok(None)` is a worker holding no body for
    /// the part, which is the pin's `actor == null` arm and answers the stored
    /// cache. An `Err` is a worker that cannot be asked at all, which C# has no
    /// equivalent of: [`worker_silence`] turns it into the failure the two
    /// callers answer, as Q530's inertia read does, and swallowing it here would
    /// leave those two arms unreachable and a dead worker answering the cache.
    fn motion(
        &self,
        physics: Option<&Physics>,
        local: u32,
    ) -> Result<([f32; 3], [f32; 3]), ferroan_physics::NativeError> {
        let stored = self.objects.script_part(local);
        // The pin refreshes each cache from its actor only while the actor
        // exists **and** is physical — `Velocity` 1050-1057 and `AngularVelocity`
        // 1101-1106 — and answers its own field otherwise (`return m_velocity`,
        // 1059; `return m_angularVelocity`, 1106). A static part is the case
        // that decides it. `llTargetOmega` on a non-physical prim takes the
        // else branch of `PrimTargetOmega` (`LSLSystemAPI.cs` 11223), writes
        // the part through `UpdateAngularVelocity` (11224) and `ApplyAngularVelocity`
        // (`SceneObjectPart.cs` 1089-1094), and the setter's own actor write is
        // skipped because the actor is not physical (1116) — so the field is the
        // only copy of the spin that exists. Ferroan's worker holds a body for a
        // static part too, at rest, and preferring that body would answer zero
        // over a spin the script set. The pair this tests is the pair the write's
        // actor guard tests (2256, 2281), with one correction the write does not
        // need and this read does. The actor's **existence** is the addressed
        // part's own, [`StoredScene::holds_actor`], while `IsPhysical` is the
        // **group root's** `PrimFlags.Physics` bit,
        // [`StoredScene::root_uses_physics`]: `ApplyPhysics` hands every member
        // of a linkset the root's effective flags (`SceneObjectGroup.cs`
        // 3163-3178, over `GetEffectiveObjectFlags` at `SceneObjectPart.cs`
        // 2645-2651) and derives `isPhysical` from them (2350), so a child's own
        // stored bit is not the number its actor was created with — and
        // [`StoredScene::physics_prims`] places every member from the root's,
        // `scene_prim`'s `physical` at 556. A child whose own bit is clear inside
        // a physical root therefore holds a dynamic welded body, and asking that
        // child's own bit would answer its stale cache over the body the group is
        // already stepping. The write at 423 needs no such correction:
        // `llSetVelocity` and `llSetAngularVelocity` both redirect to
        // `ParentGroup.RootPart` (`LSLSystemAPI.cs` 2672, 2678), so the part its
        // guard reads **is** the root.
        let physical = self.objects.root_uses_physics(local).unwrap_or(false)
            && self.objects.holds_actor(local);
        if physical
            && let Some(physics) = physics
            && let Some(state) = physics.scene_prim_state(local)?
        {
            return Ok((state.velocity, state.angular));
        }
        Ok((
            stored.as_ref().map_or([0.0; 3], |part| part.velocity),
            stored
                .as_ref()
                .map_or([0.0; 3], |part| part.angular_velocity),
        ))
    }

    /// What the worker reports for one group's part locals, keyed by local id
    /// — [`Scene::inertia_answer`]'s read, which Q530's handler shares. An
    /// unknown or hidden address answers an empty map without asking the
    /// worker, and a direct call with no worker answers one too: every part
    /// then takes the pin's `pa is null` arm, which is the actor-less
    /// condition the recording harness holds.
    fn group_states(
        &self,
        physics: Option<&Physics>,
        local_id: u32,
    ) -> Result<HashMap<u32, ferroan_physics::ScenePrimState>, ferroan_physics::NativeError> {
        let Some(physics) = physics else {
            return Ok(HashMap::new());
        };
        let Some(locals) = self.objects.group_locals(local_id) else {
            return Ok(HashMap::new());
        };
        let read = physics.scene_prim_states(&locals)?;
        let mut states = HashMap::new();
        for (local, state) in locals.iter().zip(read) {
            if let Some(state) = state {
                states.insert(*local, state);
            }
        }
        Ok(states)
    }

    /// `SceneObjectGroup.GetMass` (`SceneObjectGroup.cs` 6504-6512): the sum
    /// of every part's `GetMass` (`SceneObjectPart.cs` 2712-2716,
    /// `pa is null ? 0 : pa.Mass`) over `m_parts.GetArray()`, in store order.
    /// A part the worker does not hold answers the pin's zero.
    fn group_mass(
        &self,
        local_id: u32,
        states: &HashMap<u32, ferroan_physics::ScenePrimState>,
    ) -> Option<f32> {
        let (_, parts) = self.objects.group_parts(local_id)?;
        let mut total = 0.0f32;
        for part in &parts {
            if let Some(state) = states.get(&part.local_id) {
                total += state.mass;
            }
        }
        Some(total)
    }

    /// `SceneObjectGroup.GetCenterOfMass` (`SceneObjectGroup.cs` 6515-6545),
    /// the absolute centre: the root actor's while the root carries the
    /// `Physics` flag and the worker reports it — "physics knows better about
    /// center of mass of physical prims" (6521) — and otherwise the
    /// mass-weighted mean of every part's `GetPartCenterOfMass`
    /// (`SceneObjectPart.cs` 2727-2731, the part actor's centre or its
    /// `AbsolutePosition`), weighted by `1 / total` only when the total is
    /// not zero, so a massless group's answer stays at zero instead of
    /// dividing (6538-6543).
    ///
    /// This is [`StoredScene::inertia_data`]'s walk without its last two
    /// steps: `GetInertiaData` (6547-6569) takes the group position off the
    /// sum and turns the result by the conjugate of the root rotation, and
    /// neither belongs to `GetCenterOfMass`. The two are separate methods at
    /// the pin and answer different numbers, so the walk is written here
    /// rather than shared and undone.
    fn group_center_of_mass(
        &self,
        local_id: u32,
        states: &HashMap<u32, ferroan_physics::ScenePrimState>,
    ) -> Option<[f32; 3]> {
        let (root, parts) = self.objects.group_parts(local_id)?;
        let root_state = states.get(&root.local_id);
        if root.flags & crate::prim_flags::PHYSICS != 0
            && let Some(state) = root_state
        {
            return Some(state.center_of_mass);
        }
        let mut ptot = [0.0f32; 3];
        let mut totmass = 0.0f32;
        for part in &parts {
            let state = states.get(&part.local_id);
            let mass = state.map(|state| state.mass).unwrap_or(0.0);
            let center = state.map(|state| state.center_of_mass).unwrap_or_else(|| {
                // `AbsolutePosition` (`SceneObjectPart.cs` 1367-1374), the
                // same expression `inertia_data` computes and the same
                // `part_pose` answers.
                if part.local_id == root.local_id {
                    part.group_position
                } else {
                    let turned = crate::obb::rotate_vec(part.offset, root.rotation);
                    [
                        root.group_position[0] + turned[0],
                        root.group_position[1] + turned[1],
                        root.group_position[2] + turned[2],
                    ]
                }
            });
            ptot = [
                ptot[0] + center[0] * mass,
                ptot[1] + center[1] * mass,
                ptot[2] + center[2] * mass,
            ];
            totmass += mass;
        }
        let divisor = if totmass == 0.0 { 0.0 } else { 1.0 / totmass };
        Some([ptot[0] * divisor, ptot[1] * divisor, ptot[2] * divisor])
    }
}

/// `Util.IsNanOrInfinity` (`SceneObjectPart.cs` 1064-1067 and 1110-1113):
/// the pin replaces a non-finite value with `Vector3.Zero` before it stores
/// or forwards one, so the replacement is the value, and a refusal would be
/// a different behaviour. Component-wise, as the pin's is: .NET's
/// `IsNanOrInfinity` tests the three components and the whole vector is
/// replaced when any one of them fails.
fn normalise_motion(force: [f32; 3]) -> [f32; 3] {
    if force.iter().all(|component| component.is_finite()) {
        force
    } else {
        [0.0; 3]
    }
}

/// A worker that cannot answer, where C# has no equivalent: its actors live
/// in the scene's own process, so a read that cannot be served is a Ferroan
/// failure and the call dies as one, as Q530's inertia read dies
/// (`frame.rs`'s `scene_get_inertia_data`).
fn worker_silence(name: &str, error: ferroan_physics::NativeError) -> SceneAnswer {
    SceneAnswer::Failed(format!("{name}: the worker did not answer: {error}").into())
}

/// A gone host answers a Ferroan failure, the shape [`worker_silence`] gives
/// for the worker's two silences and the one Q480d's three dereferencing
/// writes share (`scene_part_camera.rs`'s `gone_host`). It is **not** the
/// pin's null host: both write bodies guard `m_host?.ParentGroup` and return
/// on it — 2677 for `llSetVelocity`, 2671 for `llSetAngularVelocity` — so the
/// pin's null host is its void and not a throw. Ferroan's arm answers a call
/// whose owner names no live part in the store, which is neither of the two
/// states the pin's guard tests, and the row answers that as a failure rather
/// than as the pin's void. The three getters' null host is a different answer
/// — `Vector3.Zero`, which each handler carries.
fn gone_host(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the calling part is gone, a state the pin's bodies have no arm for")
            .into(),
    )
}
