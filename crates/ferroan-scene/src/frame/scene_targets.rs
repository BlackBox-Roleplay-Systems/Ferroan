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
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q466's target row (P4.G8.3): the four LSL calls that write a group's
//! waypoint registries, and the region's per-frame walk that reads them.
//!
//! This module is Q466's own and not a Q795c move, in the shape Q480a's
//! `scene_camera_constants.rs` and Q483's `scene_agent_information.rs` set:
//! `frame.rs` is busy, so the row's methods live here from the start and that
//! file carries only the `mod` line, the four dispatch arms, the two test
//! requests and their arms, the two `Scene` literals and the `mod tests` line
//! beside it. The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).
//!
//! The registries, the eight-per-script cap and the check's arithmetic are
//! `crate::targets`, and the stored scene's eight mutators are its own. This
//! module is the frame's half of the row: the four calls a script makes, and
//! the walk the region runs. The pin's bodies are `LSLSystemAPI.cs`
//! 11176-11202 at Pin10 (the four calls, each a `m_host?.ParentGroup` and its
//! null branch) and `SceneObjectGroup.CheckAtTargets` 6389-6479 (one root's
//! check), reached from `Scene.CheckAtTargets` (`Scene.cs` 2060-2082) at 1832
//! every frame of `Scene.Update` — the one driver of that loop with no
//! `Frame % n` gate, and the frame's tick stands in for its clock as it stands
//! in for every other (D6).
//!
//! [docs/found/Q466.md](../../../../docs/found/Q466.md) carries the survey:
//! the three registries, the four consequences a recording must tell apart,
//! the divergences kept on purpose, and the gap in the pin's per-group event
//! aggregate that no row carries yet.

use super::*;

use ferroan_diag::{
    Kind, SCRIPT_TARGETS_NONFINITE_POST, SCRIPT_TARGETS_PER_OBJECT, SCRIPT_TARGETS_PER_REGION,
    SCRIPT_TARGETS_PER_SCRIPT, SCRIPT_TARGETS_UNDELIVERED_POST, drop_bound, observe,
};
use ferroan_scripting::{ScheduleError, TargetEvent, TargetPost};

/// The two cardinalities the walk reports (Q466), and what each one is. The
/// per-object figure is the pin's own eight-per-script cap times the task rows
/// one part admits (`objects.rs` 143) — one prim's worth of scripts at that cap
/// — and it is not a maximum anything enforces: a linkset root can hold up to
/// `MAX_LINKSET_PRIMS` times it, since every script in the linkset registers on
/// its root, and the pin bounds no root's waypoints at all. The per-region
/// figure is the region's object cap (`objects.rs` 137) and *is* a maximum: the
/// registry map cannot hold a key for a root the region does not admit. Neither
/// is a gate, so each is a soft high-water mark over a count the loop was going
/// to walk anyway, and the two rows under `docs/limits/` say so and say how each
/// figure was derived.
const TARGETS_PER_OBJECT: u64 =
    crate::targets::TARGETS_PER_SCRIPT as u64 * crate::objects::MAX_TASK_ITEMS;
const TARGETS_PER_REGION: u64 = crate::objects::MAX_REGION_OBJECTS;

impl Scene {
    // ── The Q466 target bindings and the region's target walk ──────────────
    //
    // The pin's four bodies are `LSLSystemAPI.cs` 11176-11182 (`llTarget`),
    // 11184-11188 (`llTargetRemove`), 11190-11196 (`llRotTarget`) and
    // 11198-11202 (`llRotTargetRemove`) at Pin10 7dbaf74dd6, and every one of
    // them opens the same three resolutions: `m_host`, the part's
    // `ParentGroup`, and the group's registries. The null host answers -1 for
    // the two registers and nothing for the two removes, before any lock.
    //
    // The registration itself is `SceneObjectGroup.RegisterTargetWaypoint`
    // (6316-6347) and `RegisterRotTargetWaypoint` (6264-6295), the removals
    // `UnregisterTargetWaypoint` (6349-6367) and `UnRegisterRotTargetWaypoint`
    // (6297-6314), and the walk is `Scene.CheckAtTargets` (`Scene.cs`
    // 2060-2082) over `SceneObjectGroup.CheckAtTargets` (6389-6479).

    /// The three resolutions every one of the four handlers runs (Q466): the
    /// owner's local id, the stored part's facts and the group's root. `None`
    /// for the gone or hidden part — the pin's `m_host?.ParentGroup` at 11178,
    /// 11186, 11192 and 11200, whose null branch answers before any lock.
    fn scene_target_root(&self, call: &SceneCall) -> Option<u32> {
        let local_id = self.scene_owner_local(&call.owner)?;
        Some(self.objects.describe(local_id)?.root_local_id)
    }

    /// `llTarget` (Q466): `m_host.ParentGroup.RegisterTargetWaypoint(m_itemID,
    /// position, range)` (`LSLSystemAPI.cs` 11176-11182), the group's
    /// region-wide position waypoint and the handle the region's one id
    /// allocator answered.
    ///
    /// The handle is allocated **before** the registration and not inside it,
    /// which is the pin's own order: `RegisterTargetWaypoint` takes
    /// `m_scene.AllocateIntId()` at 6318 and tests the eight-per-script cap at
    /// 6331 behind it, so an evicted registration still spends its handle and
    /// the next one answers the number after. The tolerance is stored squared
    /// (6322, `tolerance * tolerance`) where the rotation kind stores its own
    /// raw (6270), and the two kinds share the script's one handle list and
    /// its cap; `crate::targets::TargetRegistries::register_pos` holds all
    /// three rules and `StoredScene::register_pos_target` reaches them.
    ///
    /// The pin's `WhileOurs` holder lock has no counterpart here, for the reason
    /// `scene_open_remote_data_channel` records at `frame.rs` 24240-24242: this
    /// runs inside the script's own drive, where the script is alive by
    /// definition and the group is the scene's. The pin takes it on the two
    /// registers (11180 and 11194, the method at 586-598) and not on the two
    /// removes (11184-11188 and 11198-11202).
    ///
    /// The ninth registration for one script evicts its oldest handle at
    /// 6333-6334 and answers nothing, so the eviction is Ferroan's own readout
    /// and not the pin's: `script.targets-per-script` takes the drop, with the
    /// arrival that found the list full rather than a count the list holds.
    pub(super) fn scene_target(&self, call: &SceneCall) -> SceneAnswer {
        let Some(root) = self.scene_target_root(call) else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let Some([x, y, z]) = call.args.vectors.first() else {
            // The generated arm bounded the marker's counts before the bridge
            // ran (`args=vf`), so a call without its vector is the shape that
            // check cannot produce; the pin's body has no such branch.
            return SceneAnswer::Failed("llTarget arrived without its position".into());
        };
        let Some(tolerance) = call.args.floats.first() else {
            return SceneAnswer::Failed("llTarget arrived without its range".into());
        };
        let handle = self.local_ids.allocate() as i32;
        let registered = self.objects.register_pos_target(
            root,
            call.item.unwrap_or_else(Uuid::nil),
            [*x, *y, *z],
            *tolerance,
            handle,
        );
        if registered.evicted {
            Self::report_target_eviction("target");
        }
        SceneAnswer::Value(SceneValue::Int(handle))
    }

    /// The eviction both registers report (Q466): `script.targets-per-script`
    /// configured at the pin's own cap and observed at the arrival that found the
    /// script's handle list full, which is the cap plus one. The pin evicts at
    /// 6333-6334 and 6281-6282 and answers nothing, and its list never grows past
    /// the cap because every registration past it takes one out on the way in, so
    /// the crossing value is the ninth arrival and not a length anything holds.
    /// `crate::targets::Registered` carries the dropped handle and no count, and
    /// the count is not worth a field on it: the cap is a constant and the
    /// eviction is the only route to a number past it.
    fn report_target_eviction(route: &'static str) {
        let cap = crate::targets::TARGETS_PER_SCRIPT as u64;
        drop_bound(SCRIPT_TARGETS_PER_SCRIPT, Kind::Hard, cap, cap + 1, route);
    }

    /// The first refusal the walk can make (Q466): a reached waypoint whose target
    /// or whose pose holds a non-finite component, which `post_target` turns away
    /// because the head carries the pair into the engine's vector and rotation
    /// pushes. The bound is zero, so `configured` is 0 and `observed` is the
    /// arrival that crossed it — there is nothing to count past one, the helper
    /// logging the first in full and the rest of the minute. The route names the
    /// site and not the kind: the same walk raises both `at` kinds and the two
    /// are told apart by the post's own index, which the bound does not carry.
    fn report_nonfinite_post() {
        drop_bound(
            SCRIPT_TARGETS_NONFINITE_POST,
            Kind::Hard,
            0,
            1,
            "target-walk",
        );
    }

    /// The other loss the walk can make, and the reason it is not a line (Q466):
    /// a post the script thread's command channel refuses because its worker is
    /// gone, which `ScriptThread::submit` answers as `ScheduleError::Closed`. The
    /// bound is zero and the helper is [`Scene::report_nonfinite_post`]'s, for
    /// the reason that helper's own comment gives and for one on top: the walk
    /// runs every frame and nothing empties the scene's thread handle once the
    /// worker has exited, so a line per frame per hit would go on writing for as
    /// long as the region stands, with no bound and no id. The row under
    /// `docs/limits/` records what the pin answers the same loss — a `false`
    /// `PostScriptEvent` gives into a handler that discards it — and that a
    /// script which left is a different loss this bound does not claim.
    fn report_undelivered_post() {
        drop_bound(
            SCRIPT_TARGETS_UNDELIVERED_POST,
            Kind::Hard,
            0,
            1,
            "target-walk",
        );
    }

    /// `llTargetRemove` (Q466): `m_host.ParentGroup.UnregisterTargetWaypoint
    /// (number)` (`LSLSystemAPI.cs` 11184-11188). A handle the position
    /// registry does not hold removes nothing and the rotation registry is
    /// never consulted (6349-6367); the answer is the pin's `void` either way,
    /// and so is the gone part's.
    ///
    /// The group leaves the scene's walk once both registries are empty
    /// (6364-6365, `Scene.RemoveGroupTarget` 2054-2058), which is the stored
    /// scene's own test and not this handler's: the pin's trailing `if` reads
    /// the group, and Ferroan's walk membership is the registry map's own key
    /// set, so the two agree because nothing else inserts a waypoint.
    pub(super) fn scene_target_remove(&self, call: &SceneCall) -> SceneAnswer {
        let Some(handle) = call.args.ints.first().copied() else {
            return SceneAnswer::Failed("llTargetRemove arrived without its handle".into());
        };
        if let Some(root) = self.scene_target_root(call) {
            self.objects.unregister_pos_target(root, handle);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llRotTarget` (Q466): `m_host.ParentGroup.RegisterRotTargetWaypoint
    /// (m_itemID, rotation, tolerance)` (`LSLSystemAPI.cs` 11190-11196), the
    /// mirror of [`Scene::scene_target`] in the group's rotation.
    ///
    /// The tolerance is stored **raw in radians** (6270) where the position
    /// kind's is squared (6322), so the two kinds' negative tolerances do not
    /// mirror each other: a negative rotation tolerance rejects every target
    /// and a negative position tolerance rejects nothing, since a squared
    /// distance is never below it. Phlox stores the rotation the VM holds and
    /// coerces nothing while YEngine's wrapper normalizes it and maps the
    /// all-zero rotation to the identity; D124 makes the Phlox body the
    /// reference, so this row stores the raw four components and the recording
    /// runs on Phlox.
    ///
    /// The pin allocates the handle at 6266 and tests the cap at 6279 behind
    /// it, and the eviction tries the rotation registry first and the position
    /// registry behind it — the reverse of `llTarget`'s (6281-6284 and
    /// 6333-6336). The ninth registration reports through the same
    /// `script.targets-per-script` readout [`Scene::scene_target`] runs.
    pub(super) fn scene_rot_target(&self, call: &SceneCall) -> SceneAnswer {
        let Some(root) = self.scene_target_root(call) else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let Some(target) = call.args.rotations.first() else {
            return SceneAnswer::Failed("llRotTarget arrived without its rotation".into());
        };
        let Some(tolerance) = call.args.floats.first() else {
            return SceneAnswer::Failed("llRotTarget arrived without its tolerance".into());
        };
        let handle = self.local_ids.allocate() as i32;
        let registered = self.objects.register_rot_target(
            root,
            call.item.unwrap_or_else(Uuid::nil),
            *target,
            *tolerance,
            handle,
        );
        if registered.evicted {
            Self::report_target_eviction("rot-target");
        }
        SceneAnswer::Value(SceneValue::Int(handle))
    }

    /// `llRotTargetRemove` (Q466): `m_host.ParentGroup
    /// .UnRegisterRotTargetWaypoint(number)` (`LSLSystemAPI.cs` 11198-11202),
    /// the mirror of [`Scene::scene_target_remove`]: the rotation registry is
    /// consulted and the position registry never is (6297-6314), and the group
    /// leaves the walk once both are empty (6311-6312).
    pub(super) fn scene_rot_target_remove(&self, call: &SceneCall) -> SceneAnswer {
        let Some(handle) = call.args.ints.first().copied() else {
            return SceneAnswer::Failed("llRotTargetRemove arrived without its handle".into());
        };
        if let Some(root) = self.scene_target_root(call) {
            self.objects.unregister_rot_target(root, handle);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// The region's target walk (Q466): `Scene.CheckAtTargets` (`Scene.cs`
    /// 2060-2082) over a snapshot of the roots that hold a waypoint, the
    /// counterpart of `Scene.Update`'s call at 1832. One frame, one pass over
    /// every root, no rate gate — the pin's own driver has none.
    ///
    /// A root the scene no longer resolves leaves the pin's walk at 2076-2077.
    /// Ferroan's registry map loses its entry when the root's runtime state
    /// goes, at the five `runtime.targets.remove` sites in
    /// `StoredScene::commit_link`, `commit_solo` and `remove_group` — the same
    /// retirement the pin's `RemoveScriptTargets` (6369-6387) reaches from a
    /// derez — so an unresolvable root here is the same answer from the other
    /// side and posts nothing; the entry is left for that path to take, which is
    /// the one that knows the root is gone for good.
    ///
    /// The two poses are the ones the pin reads once per kind: `m_rootPart
    /// .GroupPosition` (6396) and `m_rootPart.RotationOffset` (6438), which
    /// `StoredScene::part_pose` answers as `root_position` and
    /// `root_rotation` — the root's group position and the root's own
    /// rotation, resolved through the same layers as every other pose read, so
    /// a pose the part's own script wrote reads back.
    ///
    /// The four listen flags go in `true`. The pin gates each kind's whole
    /// block on the object's aggregated `m_scriptListens_atTarget` and its
    /// three siblings (578-581, built at 3076-3129, tested at 6392 and 6434),
    /// and Ferroan has no aggregate this turn. The gate is the session's own,
    /// applied where the post is queued
    /// (`ferroan_scripting::thread`'s `Command::PostTarget` arm), which is
    /// observationally the same — a post to a script with no handler for it
    /// drops at its delivery either way — and it costs what the aggregate would
    /// have saved, the walk running its arithmetic for every root whether or not
    /// anyone listens. [docs/found/Q466.md](../../../../docs/found/Q466.md)
    /// records the gap, and that no row carries the aggregate yet.
    ///
    /// The hold is the replay's and not the region's: the walk runs from the
    /// tick every frame, and a test that wants the posts one raise answers
    /// sets `targets_walk_held` and raises the walk itself through
    /// `Request::TargetWalk`. The production build carries no field and no
    /// gate, so the walk is unconditional there.
    ///
    /// The walk is also where the row's two cardinalities are read (Q466), and
    /// it is the only place both are known: the pin counts no waypoints at all,
    /// its `m_groupsWithTargets` holding roots and no figure
    /// (`Scene.cs` 2048-2058). `script.targets-per-region` goes in once a frame
    /// over the root count and `script.targets-per-object` once a root over the
    /// entries its registries hold, both soft and neither a refusal, over counts
    /// the loop was going to walk anyway.
    pub(super) fn check_targets(&self) {
        #[cfg(test)]
        if self.targets_walk_held {
            return;
        }
        let Some(thread) = self.script_clock.thread.as_ref() else {
            // No script thread, so no item can hold a post. The frame loop's
            // own http pump answers the same absence and logs nothing
            // (`frame/run.rs` 607-656); a target registered before a thread
            // that then failed to start stays stored and unchecked.
            return;
        };
        let roots = self.objects.target_roots();
        observe(
            SCRIPT_TARGETS_PER_REGION,
            TARGETS_PER_REGION,
            roots.len() as u64,
            "target-walk",
        );
        for root in roots {
            let Some(pose) = self.objects.part_pose(root) else {
                continue;
            };
            let Some(registries) = self.objects.targets_of(root) else {
                continue;
            };
            observe(
                SCRIPT_TARGETS_PER_OBJECT,
                TARGETS_PER_OBJECT,
                (registries.pos_len() + registries.rot_len()) as u64,
                "target-walk",
            );
            let hits = crate::targets::check(
                &registries,
                pose.root_position,
                pose.root_rotation,
                true,
                true,
                true,
                true,
            );
            for hit in hits {
                let (script, post) = match hit {
                    crate::targets::TargetHit::At {
                        script,
                        handle,
                        target,
                        current,
                    } => (
                        script,
                        TargetPost {
                            event: TargetEvent::AtTarget,
                            handle,
                            target,
                            pos: current,
                            target_rot: [0.0; 4],
                            rot: [0.0; 4],
                        },
                    ),
                    crate::targets::TargetHit::NotAt { script } => (
                        script,
                        TargetPost {
                            event: TargetEvent::NotAtTarget,
                            handle: 0,
                            target: [0.0; 3],
                            pos: [0.0; 3],
                            target_rot: [0.0; 4],
                            rot: [0.0; 4],
                        },
                    ),
                    crate::targets::TargetHit::AtRot {
                        script,
                        handle,
                        target,
                        current,
                    } => (
                        script,
                        TargetPost {
                            event: TargetEvent::AtRotTarget,
                            handle,
                            target: [0.0; 3],
                            pos: [0.0; 3],
                            target_rot: target,
                            rot: current,
                        },
                    ),
                    crate::targets::TargetHit::NotAtRot { script } => (
                        script,
                        TargetPost {
                            event: TargetEvent::NotAtRotTarget,
                            handle: 0,
                            target: [0.0; 3],
                            pos: [0.0; 3],
                            target_rot: [0.0; 4],
                            rot: [0.0; 4],
                        },
                    ),
                };
                // `post_target` refuses a non-finite pair itself and hands every
                // other outcome to `submit`, which answers only `Backlog` or
                // `Closed`. Only the first is what
                // `script.targets-nonfinite-post` means, so the two are told
                // apart here and the bound is raised for the refusal alone. Both
                // go through the bound and not through a line here: the walk runs
                // every frame, so a line per frame per target would be unbounded
                // and would carry no id, while `hit` already suppresses the rest
                // of the minute under the id. A `Backlog` is the scripting
                // layer's own condition and it reports that there, under
                // `script.command-queue`, so counting it here would report one
                // refusal twice. A `Closed` is the worker's channel being gone
                // and reports under `script.targets-undelivered-post`, which is
                // what keeps the loss visible without a line per frame.
                if let Err(error) = thread.post_target(script, post) {
                    match error {
                        ScheduleError::Engine(_) => Self::report_nonfinite_post(),
                        ScheduleError::Backlog => {}
                        // `submit` maps every other refusal of the command slot
                        // to `Closed`, so this arm is the gone worker. The catch-all
                        // stays: a variant added later reports here rather than
                        // vanishing into the same silence.
                        _ => Self::report_undelivered_post(),
                    }
                }
            }
        }
    }
}
