// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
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
// Cite LSLSystemAPI.cs 1–7 and 9–37, and the contributor lines and BSD grant at
// 1–26 of the two OpenSimulator files named below. The full Halcyon terms are
// also in licenses/Halcyon.txt and the OpenSimulator terms in
// licenses/OpenSimulator-BSD-3-Clause.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 2350-2361 (llMoveToTarget),
//     2363-2367 (llStopMoveToTarget), 2400-2404 (llSetBuoyancy),
//     2406-2413 (llSetHoverHeight), 2415-2419 (llStopHover) and
//     2420-2429 (llGroundRepel)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs 3663-3696
//     (MoveToTarget), 3698-3720 (StopMoveToTarget) and 3866-3911
//     (SetHoverHeight)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs 1730-1758
//     (Buoyancy), 3776-3779 (SetBuoyancy), 2773-2776 (SetHoverHeight) and
//     2778-2781 (StopHover)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the six bodies keep the pin's order and its void answers, a
// refusal included, because the pin's `return` is nothing a caller can see.
// The guard they share is the actor the region placed for the part — the pin's
// `PhysActor != null`, read here as [`StoredScene::holds_actor`], the same
// admission `physics_prims` runs — and never the part's own `PrimFlags.Physics`
// bit, which is the dynamic flag. Where the pin runs on the scene thread with
// the actor in hand, the frame stores the group's remembered fields and
// forwards the write to the physics worker over its three seams, so a part with
// no worker stores and forwards nothing. The stored scene's pose and admission,
// the worker's seams and the region's collidable setting are this repository's
// own code and keep their own origins in their own files, so no further origin
// enters this header.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q466a's row (P4.G8.3a): the six script calls that drive a placed body —
//! `llMoveToTarget` and `llStopMoveToTarget`, `llSetBuoyancy`,
//! `llSetHoverHeight`, `llStopHover` and `llGroundRepel`.
//!
//! This module is the row's own, in the shape Q466's `scene_targets.rs` set:
//! `frame.rs` is busy, so the row's methods live here from the start and that
//! file carries only the `mod` line, the six dispatch arms, the three test
//! requests and their arms, the two write-shape enums, the two `Scene`
//! literals and the `mod tests` line beside it.
//! [docs/found/Q466.md](../../../../docs/found/Q466.md) section 2 carries the
//! survey and the split: Q466 owns the check walk, this row owns the drive
//! walk, the buoyancy region path and the part's buoyancy field.
//!
//! The pin's six bodies are `LSLSystemAPI.cs` 2350-2361 (`llMoveToTarget`),
//! 2363-2367 (`llStopMoveToTarget`), 2400-2404 (`llSetBuoyancy`),
//! 2406-2413 (`llSetHoverHeight`), 2415-2419 (`llStopHover`) and
//! 2420-2429 (`llGroundRepel`) at Pin10 7dbaf74dd6. The move pair opens the
//! `m_host?.ParentGroup` null check the target row's four open and carries no
//! actor guard; the hover trio each opens `m_host?.PhysActor == null`. The
//! group side is `SceneObjectGroup.MoveToTarget` 3663-3696,
//! `StopMoveToTarget` 3698-3720 and `SetHoverHeight` 3866-3911; the buoyancy
//! side is `SceneObjectPart.SetBuoyancy` 3776-3779 into the `Buoyancy`
//! property at 1730-1758, and the part's `SetHoverHeight` 2773-2776 and
//! `StopHover` 2778-2781 forward the hover trio to the group.
//!
//! The worker's half — the three seams `set_scene_prim_move`,
//! `set_scene_prim_buoyancy` and `set_scene_prim_hover`
//! (`crates/ferroan-physics/src/thread.rs`), the target controller behind the
//! move seam and the buoyancy path the placement reads — is this row's
//! physics half, and the group's remembered fields are the stored scene's
//! move, hover and buoyancy stores. This module is the frame's half: the six
//! calls a script makes, what each stores, what each forwards to the worker
//! and what each refuses.

use super::*;

impl Scene {
    // ── The Q466a drive bindings: move-to-target, buoyancy and hover ──────
    //
    // The pin's six bodies are `LSLSystemAPI.cs` 2350-2429 at Pin10
    // 7dbaf74dd6, and every one of them answers the generated binding's
    // `void`: a refusal — a null host, an absent actor, a worn group —
    // answers the same void the success does, the pin's `return` being
    // nothing a caller can see. The guards differ per family and each
    // handler's doc carries its own citations.

    /// Whether the part at `local_id` holds the actor the pin's guards read
    /// (Q466a): a physics worker is running and the region placed an actor
    /// for that part — [`StoredScene::holds_actor`], the admission test
    /// `physics_prims` runs, and the pin's `PhysActor != null`.
    ///
    /// The pin's guards read the actor itself and never the part's
    /// `PrimFlags.Physics` bit: the move pair's group methods read the root's
    /// `RootPart.PhysActor` (`SceneObjectGroup.cs` 3679-3680 and
    /// 3713-3714), the hover trio's LSL bodies read the calling part's
    /// `m_host?.PhysActor` (`LSLSystemAPI.cs` 2408, 2417 and 2424) and the
    /// hover trio's group method reads the root's too (3876-3878). The bit is
    /// the dynamic flag, and `ApplyPhysics` makes an actor for a part that is
    /// not phantom, or physical, or a volume detector, nulling it only in the
    /// else (`SceneObjectPart.cs` 2350-2366) — so a plain box whose Physics
    /// bit is clear holds one and drives, and `JoltPrim.IsPhysical` is a
    /// further field of that actor rather than the actor (`JoltPrim.Targets.cs`
    /// 224-245 keeps an armed request while it is false). A worn attachment
    /// holds no actor in either implementation — the pin's own comment at
    /// `SceneObjectGroup.cs` 3870-3871 reading "while worn the prims have no
    /// actor", and the placement here ending `!attachment`
    /// (`stored_scene.rs`'s `actor_clamps_scale`) — so each handler refuses
    /// the attachment before this read.
    fn holds_actor(&self, local_id: u32, physics: Option<&Physics>) -> bool {
        physics.is_some() && self.objects.holds_actor(local_id)
    }

    /// The water flag's hover type (`LSLSystemAPI.cs` 2409-2412 and
    /// 2423-2426): nonzero picks `PIDHoverType.GroundAndWater` (1), zero
    /// `PIDHoverType.Ground` (0) — "whichever is higher" for the water true,
    /// the ground alone for the false. The pin writes the two forms — a
    /// ternary in `llSetHoverHeight`, an `if` in `llGroundRepel` — and the
    /// two answer the same.
    fn hover_type_of(water: i32) -> u8 {
        if water != 0 { 1 } else { 0 }
    }

    /// `llMoveToTarget` (Q466a): the pin's body at `LSLSystemAPI.cs`
    /// 2350-2361 — a null host or group runs nothing (2352), else a target
    /// outside the region has X and Y clamped to `[0, size - 0.01]`
    /// (2354-2358) — Z never. The pin asks its grid (`RegionExistsAt`
    /// 2248-2254): a position past the edge answers false where no region
    /// sits there, and the frame carries no grid client and no neighbour
    /// table, so every outside target clamps here — the divergence the
    /// region-position row already recorded for the pin's neighbouring-region
    /// answer (`scene_position.rs`'s `llSetRegionPos`). The clamp is
    /// `Math.Clamp`'s shape (2357-2358) and a NaN target stays NaN: .NET's
    /// typed `Clamp` overloads read the same three-way comparisons Rust's
    /// `clamp` reads, both engines answering NaN for a NaN argument — each
    /// measured on this host, 24 Dec 2026 (`Math.Clamp(float.NaN, 0f,
    /// 255.99f)` on dotnet 10.0.114 and `f32::NAN.clamp(0.0, 255.99)` on
    /// rustc, both NaN).
    ///
    /// Then the group's `MoveToTarget` (`SceneObjectGroup.cs` 3663-3696): a
    /// tau of 0 or less does nothing and leaves an earlier target as it is —
    /// NaN included, `tau > 0` being false for it (3665-3667) — and an
    /// attachment's routes on to the wearer's presence (`avatar.MoveToTarget`,
    /// 3669-3674), which Ferroan's avatar port has no writer for yet and
    /// which stores nothing of the group's, so the no-op is the group's whole
    /// behaviour here. A free group under its grab lock remembers
    /// (`m_scriptMoveActive = true`, the target and the tau, 3683-3685) and
    /// writes the root's actor — `PIDTarget`, `PIDTau`, `PIDActive = true`
    /// (3689-3691) — when it holds one; a root without an actor stores
    /// nothing at all. The pin's `if (m_grabbed) return` (3686-3687) has no
    /// Ferroan state: the region has no drag.
    pub(super) fn scene_move_to_target(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        let Some([x, y, z]) = call.args.vectors.first() else {
            return SceneAnswer::Failed("llMoveToTarget arrived without its vector".into());
        };
        let Some(tau) = call.args.floats.first() else {
            return SceneAnswer::Failed("llMoveToTarget arrived without its float".into());
        };
        let root = facts.root_local_id;
        let mut target = [*x, *y, *z];
        let in_region = target[0] >= 0.0
            && target[0] < REGION_EDGE[0]
            && target[1] >= 0.0
            && target[1] < REGION_EDGE[1];
        if !in_region {
            target[0] = target[0].clamp(0.0, REGION_EDGE[0] - 0.01);
            target[1] = target[1].clamp(0.0, REGION_EDGE[1] - 0.01);
        }
        // The pin's guard is positive — `if (tau > 0)` (3667) — and a NaN
        // fails that comparison as well, so the test is carried the pin's way
        // round and the refusal negates a stored bool, the form the look-at
        // strength uses (`target_body.rs` 783-789). The silent-fail rule
        // (3665-3667): 0, a negative, a NaN.
        let tau_positive = *tau > 0.0;
        if !tau_positive {
            return gone;
        }
        if facts.attachment {
            return gone;
        }
        if !self.holds_actor(root, physics) {
            return gone;
        }
        self.objects.set_move_state(
            root,
            MoveState {
                active: true,
                target,
                tau: *tau,
            },
        );
        if let Some(physics) = physics {
            if let Err(error) = physics.set_scene_prim_move(root, target, *tau, true) {
                log::error!("ferroan-scene: the move-to request did not reach the worker: {error}");
            }
            // Tests only: the record the replay reads back, as the
            // float-on-water handler's is (`Scene::move_forwarded`). The
            // worker's seam stores the request until the region's drive
            // reads it, and nothing in a scene reads it back, so this is the
            // observation that the handler ran the forward the pin's body
            // runs.
            #[cfg(test)]
            self.move_forwarded
                .push((root, MoveWrite::Arm { target, tau: *tau }));
        }
        gone
    }

    /// `llStopMoveToTarget` (Q466a): the pin's body at `LSLSystemAPI.cs`
    /// 2363-2367 — a null host or group runs nothing (2365), else the group's
    /// `StopMoveToTarget` (`SceneObjectGroup.cs` 3698-3720): an attachment's
    /// resets the wearer's move target (`avatar?.ResetMoveToTarget`,
    /// 3700-3704), which Ferroan's avatar port has no writer for yet, so the
    /// no-op is the branch's whole behaviour here. A free group under its
    /// grab lock clears `m_scriptMoveActive` (3709) — before the grabbed check
    /// and the actor write, so the clear runs whatever the root holds — and
    /// writes the root's actor's `PIDActive = false` when it holds one
    /// (3713-3715). The pin then schedules the root's terse update — "send a
    /// stop information", 3718, into `ScheduleTerseUpdate`
    /// (`SceneObjectPart.cs` 3442-3469) — and the stored scene's
    /// `schedule_terse_update` runs the same ride with no content change:
    /// the root's dirty record takes the stamp unconditionally, so the stop
    /// is observable through `take_physics_dirty` without a viewer byte
    /// anywhere. The pin's `if (m_grabbed) return` (3710-3711) has no
    /// Ferroan state, the region having no drag.
    pub(super) fn scene_stop_move_to_target(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        let root = facts.root_local_id;
        if facts.attachment {
            return gone;
        }
        self.objects.clear_move_active(root);
        if self.holds_actor(root, physics)
            && let Some(physics) = physics
        {
            if let Err(error) = physics.set_scene_prim_move(root, [0.0; 3], 0.0, false) {
                log::error!("ferroan-scene: the move-to stop did not reach the worker: {error}");
            }
            // Tests only: the record the replay reads back, as the arm's is.
            #[cfg(test)]
            self.move_forwarded.push((root, MoveWrite::Disarm));
        }
        self.objects.schedule_terse_update(root);
        gone
    }

    /// `llSetBuoyancy` (Q466a): the pin's body at `LSLSystemAPI.cs`
    /// 2400-2404 — a null host, a null group or a deleted group runs nothing
    /// (2402), else `ParentGroup.RootPart.SetBuoyancy(buoyancy)` (2403,
    /// `SceneObjectPart.cs` 3776-3779 into the `Buoyancy` property at
    /// 1730-1758). The property routes a child's value to the root (the
    /// handler's `facts.root_local_id` already did), an attachment's routes
    /// on to the wearer's presence (`SetWearerBuoyancy`, 1748-1752, whose
    /// method is `SceneObjectGroup.cs` 6803-6807 and which Ferroan's avatar
    /// port has no writer for) and falls through to the store, and a part
    /// holding an actor writes `PhysActor.Buoyancy` — the worker's seam
    /// carries the pin's setter's refusals and its legacy fold, the physics
    /// row's own record. Every root stores `m_buoyancy` beside it, actor or
    /// not (1756), which is what a later actor creation reads
    /// (`SceneObjectPart.cs` 5076) and what the placement's `PrimDynamics`
    /// now reads from this row's overlay. The pin's `IsDeleted` guard and
    /// Ferroan's gone-part check answer the same nothing: a deleted group's
    /// parts leave the store, as the pin's deletion removes them.
    pub(super) fn scene_set_buoyancy(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        let Some(value) = call.args.floats.first() else {
            return SceneAnswer::Failed("llSetBuoyancy arrived without its float".into());
        };
        let root = facts.root_local_id;
        // The root's stored value, whatever the actor holds: the pin's
        // setter stores `m_buoyancy` on every path that reaches the root,
        // the attachment's fall-through included.
        self.objects.set_buoyancy(root, *value);
        if !facts.attachment
            && self.holds_actor(root, physics)
            && let Some(physics) = physics
        {
            if let Err(error) = physics.set_scene_prim_buoyancy(root, *value) {
                log::error!("ferroan-scene: the buoyancy write did not reach the worker: {error}");
            }
            // Tests only: the record the replay reads back — every pair the
            // handler actually sent to the worker, refusals included. The
            // worker's own store is unobservable from the frame (the value it
            // holds after the legacy fold is the worker's business), so this
            // record is the observation that the actor write ran.
            #[cfg(test)]
            self.buoyancy_forwarded.push((root, *value));
        }
        gone
    }

    /// `llSetHoverHeight` (Q466a): the pin's body at `LSLSystemAPI.cs`
    /// 2406-2413 — a null host or a calling part without an actor runs
    /// nothing (2408) — else the water flag picks the hover type
    /// ([`Scene::hover_type_of`]) and `m_host.SetHoverHeight(height,
    /// hoverType, tau)` runs (2412): the part's (`SceneObjectPart.cs`
    /// 2773-2776) forwards to the group's `SetHoverHeight`
    /// (`SceneObjectGroup.cs` 3866-3911). There an attachment's routes on to
    /// the wearer's presence and returns — the pin's own comment reading
    /// "while worn the prims have no actor" (3870-3871), and a worn part
    /// holding no actor in either implementation, so the handler refuses the
    /// attachment before its two guards read. A free group under its grab lock
    /// remembers (`m_scriptHoverActive = height != 0f`, then height, type,
    /// tau and the repel flag — the repel false on this call, 3885-3891) and
    /// writes the actor: a nonzero height sets `PIDHoverHeight/Type/Tau/Repel`
    /// and `PIDHoverActive = true`, a zero height only clears
    /// `PIDHoverActive` (3897-3908). The pin's `if (m_grabbed) return`
    /// (3893-3894) has no Ferroan state, the region having no drag.
    pub(super) fn scene_set_hover_height(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        let Some(height) = call.args.floats.first() else {
            return SceneAnswer::Failed("llSetHoverHeight arrived without its first float".into());
        };
        let Some(water) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetHoverHeight arrived without its integer".into());
        };
        let Some(tau) = call.args.floats.get(1) else {
            return SceneAnswer::Failed("llSetHoverHeight arrived without its second float".into());
        };
        let root = facts.root_local_id;
        if facts.attachment {
            return gone;
        }
        // The pin's two guards compose: the LSL body's caller actor (2408) and
        // the group's root actor (3876-3878). A child the region placed no
        // actor for — one stored with no shape type, which returns at 2342-2348
        // before `AddToPhysics` — the pin refuses at the caller's actor while
        // the move pair still arms the root, and the two reads answer the same.
        if !self.holds_actor(local_id, physics) || !self.holds_actor(root, physics) {
            return gone;
        }
        let hover_type = Self::hover_type_of(*water);
        self.objects
            .set_hover_state(root, *height, hover_type, *tau, false);
        Self::forward_hover(self, root, *height, hover_type, *tau, false, physics);
        gone
    }

    /// `llStopHover` (Q466a): the pin's body at `LSLSystemAPI.cs`
    /// 2415-2419 — the same caller guard as `llSetHoverHeight`'s (2417) — else
    /// `m_host.StopHover()` (2418, `SceneObjectPart.cs` 2778-2781), which is
    /// the group's `SetHoverHeight(0f, PIDHoverType.Ground, 0f)`: the zero
    /// height clears the actor's `PIDHoverActive` and the group's
    /// `m_scriptHoverActive`, leaving the remembered height, type, tau and
    /// repel as they were — the repel parameter defaults false, so the stop
    /// does not carry `llGroundRepel`'s flag into the remember.
    pub(super) fn scene_stop_hover(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        let root = facts.root_local_id;
        if facts.attachment {
            return gone;
        }
        if !self.holds_actor(local_id, physics) || !self.holds_actor(root, physics) {
            return gone;
        }
        self.objects.set_hover_state(root, 0.0, 0, 0.0, false);
        Self::forward_hover(self, root, 0.0, 0, 0.0, false, physics);
        gone
    }

    /// `llGroundRepel` (Q466a): the pin's body at `LSLSystemAPI.cs`
    /// 2420-2429 — the same guards and the same water flag as
    /// `llSetHoverHeight`'s, and `repel: true` on the group's
    /// `SetHoverHeight` (2428): Halcyon's `PIDHoverFlag.Ground|Repel` (the
    /// hover members plus the repel flag, `PhysicsActor.cs` 558-562), which
    /// tells an engine the object is only pushed up. The pin's own comment
    /// (`JoltPrim.Targets.cs` 27-30) reads the difference: under SecondLife
    /// behaviour the spring does not tell the two apart and the repel acts as
    /// the hover does; under InWorldz — the default — it only pushes, the
    /// comment the physics row's target body follows.
    pub(super) fn scene_ground_repel(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        let Some(height) = call.args.floats.first() else {
            return SceneAnswer::Failed("llGroundRepel arrived without its first float".into());
        };
        let Some(water) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGroundRepel arrived without its integer".into());
        };
        let Some(tau) = call.args.floats.get(1) else {
            return SceneAnswer::Failed("llGroundRepel arrived without its second float".into());
        };
        let root = facts.root_local_id;
        if facts.attachment {
            return gone;
        }
        if !self.holds_actor(local_id, physics) || !self.holds_actor(root, physics) {
            return gone;
        }
        let hover_type = Self::hover_type_of(*water);
        self.objects
            .set_hover_state(root, *height, hover_type, *tau, true);
        Self::forward_hover(self, root, *height, hover_type, *tau, true, physics);
        gone
    }

    /// One hover handler's worker forward (Q466a): the pin's group writes the
    /// actor's height, type, tau, repel and active flag on a nonzero height
    /// and only the active flag on a zero one (`SceneObjectGroup.cs`
    /// 3897-3908), and the worker's seam runs the same two shapes — a nonzero
    /// height stores the request and activates, a zero one clears the active
    /// flag and leaves the remembered fields. The record is the test's read of
    /// the forward, as the float-on-water and inertia handlers' are: every
    /// pair the handler actually sent, refusals included, the worker's own
    /// store being unobservable from the frame.
    fn forward_hover(
        _scene: &mut Scene,
        root: u32,
        height: f32,
        hover_type: u8,
        tau: f32,
        repel: bool,
        physics: Option<&Physics>,
    ) {
        let Some(physics) = physics else {
            return;
        };
        let result = if height != 0.0 {
            physics.set_scene_prim_hover(root, height, hover_type, tau, repel, true)
        } else {
            physics.set_scene_prim_hover(root, 0.0, 0, 0.0, repel, false)
        };
        if let Err(error) = result {
            log::error!("ferroan-scene: the hover request did not reach the worker: {error}");
        }
        // Tests only: the record the replay reads back — the pair the pin's
        // two shapes answer, a nonzero height the set and a zero one the
        // clear.
        #[cfg(test)]
        _scene.hover_forwarded.push((
            root,
            if height != 0.0 {
                HoverWrite::Set {
                    height,
                    hover_type,
                    tau,
                    repel,
                }
            } else {
                HoverWrite::Clear
            },
        ));
    }
}
