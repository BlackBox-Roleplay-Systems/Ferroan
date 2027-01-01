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
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs.
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs,
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsScene.cs
//   Source/OpenSim.Region.Framework/Scenes/SimStatsReporter.cs
//   Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs
//   plus 6 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The frame loop itself: the thread's `run`, the tick it drives, the
//! wake it waits for, and the two physics hand-offs it makes.
//!
//! Q795b moved these out of `crate::frame` and edited no body, so a
//! feature that edits one of them lands here and not in `frame.rs`,
//! and a merge that changes one of them lands here too. The split
//! command runs only against an unsplit `frame.rs`: once the move
//! has landed, main's `frame.rs` declares this module and the command
//! refuses it, so a later round resolves in the child modules, or
//! restores the `frame.rs` from before the declarations landed and
//! re-runs `split all`. Every item is
//! `pub(super)`, which is the visibility a private item of
//! `crate::frame` had before the move: the frame module and its
//! descendants, and no one else. The measurement behind the split and
//! the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::physics_sit::submit_sit_rays;
use super::scene_contact_subscription::refresh_contact_subscriptions;
use super::scene_state::FrameBridge;
use super::script_ends::drain_script_ends;
use super::*;
use crate::stored_scene::PhysicsDirty;
use ferroan_diag::SCRIPT_HTTP_RESPONSE_POST;
use ferroan_scripting::{HttpResponsePost, POST_HTTP_BODY_BYTES, POST_KEY_BYTES};

/// The next tick is one frame after the last one was due, as `Scene.Update`
/// sleeps for what is left of `FrameTime`. A tick that started more than a
/// frame late runs the next one at once and does not try to catch up further.
pub(super) fn next_tick(due: Instant, started: Instant) -> Instant {
    let next = due + frame_wait();
    if next < started { started } else { next }
}

/// `AddPrimShape` and `RemovePrim` for the restored and rezzed groups that
/// changed since the last call, or for every live group when `all` is set.
/// The worker's region scene is what the camera ray casts against. A root
/// whose parts would make the bodies it already has keeps them: an edit that
/// does not touch the actor (a name or a description,
/// `SceneObjectPart.cs` 1152–1157) leaves a falling body where it has
/// fallen. A root whose parts changed only friction or restitution gives the
/// bodies the new material in place (`JoltPrim.cs` 1382–1432). A root whose
/// parts changed only their size or shape re-cooks them where they are
/// (`JoltPrim.cs` 1141–1168): a lone part keeps its body and its handle, a
/// welded part keeps its place in its root's compound, and the old shape's
/// contacts go with the swap. A root whose parts changed only their
/// buoyancy keeps the bodies and gives them the new value in place
/// (`JoltPrim.cs` 1784–1808), as a `llSetBuoyancy`'s stored overlay
/// reaching a later edit leaves it. Any other changed root loses the bodies
/// it had and gets the ones its parts make now, and a root that qualifies gets
/// the stored force pair pushed into the new bodies where the pin's hand-off
/// would: `SceneObjectPart.AddToPhysics` 5136–5148 re-pushes `pa.Force` and
/// `pa.Torque` on a new root actor only under its two guards, the route's
/// `applyDynamics` and the part not being a vehicle, the pair surviving the
/// recreate on the part (`SceneObjectPart.cs` 404-405) and not on the body. The
/// first guard is read off the mark's reason and not off the record alone: a
/// root the worker held a body for qualifies, and so does a root the ground
/// detach marked, whose `ApplyPhysics` passes `isPhysical` for `applyDynamics`
/// (2360) although the wear removed its actor; a root placed after any other
/// route took its body away does not (Q464).
///
/// The placement's own answer corrects the record (Q199a): `physics_placed`
/// keeps only the parts the worker holds after a sync that placed fewer than
/// it asked for, or that the worker did not answer at all, because the sit
/// route reads the record as the pin reads `PhysActor != null`
/// (`ScenePresence.cs` 3681–3692) and a claim the worker refused would
/// dispatch the sit into the ignore status — which `PhysicsSitResponse`
/// 3718–3719 drops bare — leaving the viewer unseated where the pin's
/// no-actor branch seats at the clicked point. The correction's two error
/// arms answer the refusal and not the bare `Err`: only an answer that means
/// the worker is gone (`worker_is_gone`) takes a batch's claims back, and an
/// error a live worker gave keeps them, because the worker may still hold
/// the bodies an earlier sync placed under those locals
/// (docs/found/Q199a.md carries the choice).
pub(super) fn sync_prim_bodies(physics: &Physics, scene: &mut Scene, all: bool) {
    // Every live root on the startup sync, and the marks the frame's own doors
    // raised since the last call otherwise. Each carries the reason it was
    // raised ([`PhysicsDirty`]), which is the pin's `applyDynamics` and the
    // second half of the re-push test below: a mark with no previous body to
    // read is the ground detach's, and that one route does give the pair.
    let marks = if all {
        scene
            .objects
            .physics_roots()
            .into_iter()
            .map(|root| (root, PhysicsDirty::Flags))
            .collect::<Vec<_>>()
    } else {
        scene.objects.take_physics_dirty()
    };
    if marks.is_empty() {
        return;
    }
    let mut remove = Vec::new();
    let mut place = Vec::new();
    let mut materials = Vec::new();
    let mut recook = Vec::new();
    let mut buoyancies = Vec::new();
    // Q932: the roots whose contact-event gate moved, each carrying its own
    // parts' `(local, wants)`, pushed to the worker after the loop. Q932 review
    // FIX 1 lifts the gate out of the four in-place tests below, so a group
    // whose parts are grouped by root here and not one flat list of entries.
    // Bounded by the placed set, which `physics.scene-bodies` caps on **bodies**;
    // the seam's own bound counts slots and a welded child takes an entry
    // without one (`physics.contact-batch`), which is why the chunks below are
    // the frame's own and not the bound's (Q932 review FIX 2).
    let mut gate_groups: Vec<(u32, Vec<(u32, bool)>)> = Vec::new();
    // Of those, the roots whose record this call writes twice: once with the
    // gate the worker held before, so the bodies claim does not go with a gate
    // the worker refused, and once with the gate it answered for. A refused
    // root keeps the first, so its next refresh re-derives the same move and
    // sends it again instead of skipping it against a claim nobody took
    // (Q932 review FIX 2).
    let mut gate_deferred: Vec<(u32, Vec<ferroan_physics::ScenePrim>)> = Vec::new();
    // The roots whose record this call wrote from what it asked the worker to
    // place. The sync's own answer corrects those records below; the
    // keep-the-bodies branches above do not need it, because the bodies they
    // keep were vouched for by an earlier sync and the worker still holds
    // them under the same locals.
    let mut placed_roots: Vec<u32> = Vec::new();
    // Of those, the roots the re-push below reads the stored pair for (Q464).
    // Two qualify, and the pin's two `AddToPhysics` callers are why the test is
    // not one: a root the worker already held a body for, and a root the ground
    // detach marked, whose `so.ApplyPhysics()` (`AttachmentsModule.cs` 882)
    // passes `isPhysical` for `applyDynamics` (`SceneObjectPart.cs` 2360) and so
    // gives the pair at 5143–5146 even though `AttachToAgent` removed the actor
    // at 1138–1142 left this root with none. A root whose body an earlier sync
    // took away through any other route is the `pa == null` arm of
    // `UpdatePrimFlags`, which passes `applyDynamics` false (4990–4992) and so
    // gives nothing.
    let mut repush_roots: Vec<u32> = Vec::new();
    // Q932 review, the refused replacement: the roots the sync below removes and
    // places again, each one a root the diff found neither kept in place nor new.
    // A root is in here when the record named parts for it and the descriptor
    // names different ones, which is the body-replacement path, and the roots are
    // collected here because the answer to a refused batch names **roots** and
    // the loop is the only place that knows which root a carried local belongs
    // to. `placed_roots` is not the same list and does not cover it: it holds the
    // roots the batch places something for, and a root every one of whose parts
    // left the scene is in neither — its `place` is empty, so it is not among
    // `placed_roots`, and its record goes with the parts. A root in here has an
    // `old`, so the batch may take away a body the worker still holds.
    let mut replaced_roots: Vec<u32> = Vec::new();
    for (root, reason) in marks {
        let mut prims = scene.objects.physics_prims(root);
        // Q932: the store builds the descriptor carrying `hassound`, the first
        // disjunct of the pin's subscribe test, and the mask half needs the
        // script thread's words, which only this thread reads. The two meet
        // here and nowhere else, so every descriptor the diff below compares and
        // every descriptor `physics_placed` keeps has been through it.
        scene.apply_contact_subscription(&mut prims);
        // Read before the record goes: whether the worker held this root's own
        // body is the pin's `PhysActor` at the hand-off, and the record is the
        // frame's answer to that question (`holds_actor`'s note).
        let held_body = scene
            .physics_placed
            .get(&root)
            .is_some_and(|old| old.iter().any(|prim| prim.local == root));
        // Q932 review FIX 5: this root's parts whose gate the worker **may**
        // have taken while an earlier pass's confirmation read was refused,
        // each carrying the gate the descriptor asks for **now**. That read
        // runs after the setter has been over every entry, so a refused one
        // confirms none of the writes that landed and the record keeps the gate
        // the worker was placed with for every part of the batch. The record is
        // then wrong in a way the diff below cannot see: a script whose word
        // returns to its previous value puts the descriptor back at the gate the
        // record holds, the equality test skips the root, and the part the
        // worker moved is never sent again. Those parts join the group anyway —
        // Pin10 reapplies the subscription to **every** part when the root's
        // masked events change (`SceneObjectGroup.cs` 3118-3125 over
        // `SceneObjectPart.cs` 5439), subtracting the handler before it adds it
        // and skipping nothing for standing at the value asked for, so a retry
        // sends a part whether or not its gate moved. A refused **placement**
        // leaves the same mark for the same reason one door over: the batch that
        // ran nothing took the old body's gate with it while the record claims
        // the descriptor's, and the review's measurement is a rotation on that
        // retry taking the body-replacement path instead of the gate's. The set
        // is empty on every pass but the ones after a refused read or a refused
        // placement, and the scan is over this root's parts alone, so the common
        // frame costs one `is_empty`.
        let uncertain: Vec<(u32, bool)> = if scene.physics_gate_uncertain.is_empty() {
            Vec::new()
        } else {
            prims
                .iter()
                .filter(|prim| scene.physics_gate_uncertain.contains(&prim.local))
                .map(|prim| (prim.local, prim.wants_contact_events))
                .collect()
        };
        if let Some(old) = scene.physics_placed.remove(&root) {
            if old == prims && uncertain.is_empty() {
                scene.physics_placed.insert(root, old);
                continue;
            }
            // Q932 review FIX 1: the gate is lifted out of the four tests below
            // and collected on its own, because one mark can carry a
            // `llSetBuoyancy`'s stored overlay **and** a script's word at once.
            // The overlay route writes the stored value and the live actor
            // together (`scene_move_hover_buoyancy.rs` 354 and 359) and leaves
            // the record the part was placed with, so a refresh that sees both
            // differences used to match no test and take the fall-through, which
            // removes the body and places it again at the stored pose — a part
            // that had fallen 5.8 m back at the height it was rezzed at, because
            // a script set a buoyancy and entered a state holding a handler.
            // `carries_old_gate` is `prims` with every part's gate put back to
            // what the record held, so the four tests compare a part's pose,
            // flags, material, shape and buoyancy alone and a combined change
            // takes the in-place route it is owed. The pin updates both on the
            // existing actor and recreates nothing (`SceneObjectPart.cs`
            // 1754–1757 and `JoltPrim.cs` 2571–2580 at Pin10 `7dbaf74dd6`).
            // `gates` is the same difference the other way round: the moves the
            // worker is asked for after the loop. Both read the two lists as the
            // same parts, which `same_parts` alone establishes: `carries_old_gate`
            // is a zip, a zip stops at the shorter list, and a root whose part
            // count moved would be compared against a prefix of itself.
            let same_parts = old.len() == prims.len();
            let carries_old_gate: Vec<ferroan_physics::ScenePrim> = old
                .iter()
                .zip(&prims)
                .map(|(was, now)| ferroan_physics::ScenePrim {
                    wants_contact_events: was.wants_contact_events,
                    ..*now
                })
                .collect();
            let gates: Vec<(u32, bool)> = if same_parts {
                let moved = old
                    .iter()
                    .zip(&prims)
                    .filter(|(was, now)| was.wants_contact_events != now.wants_contact_events)
                    .map(|(_, now)| (now.local, now.wants_contact_events))
                    .collect::<Vec<_>>();
                if uncertain.is_empty() {
                    moved
                } else {
                    // FIX 5: appended and not merged, so a part whose gate moved
                    // is sent once with the gate it moved to and an uncertain
                    // part whose gate stands is sent with the one it stands at.
                    // The set is the membership test and not a scan of `moved`,
                    // for the reason `in_chunk` below gives: a linkset longer
                    // than the bound has parts in both kinds at once, and a scan
                    // per part is quadratic in the region's part cap.
                    let mut gates = moved;
                    let mut sent: std::collections::BTreeSet<u32> =
                        gates.iter().map(|(local, _)| *local).collect();
                    for (local, wants) in uncertain {
                        if sent.insert(local) {
                            gates.push((local, wants));
                        }
                    }
                    gates
                }
            } else {
                Vec::new()
            };
            let mut kept = false;
            if same_parts && carries_old_gate == old {
                // Only the gate moved. Q932: `JoltPrim.SubscribeEvents` and
                // `UnSubscribeEvents` (`JoltPrim.cs` 2286–2296 at Pin9
                // `41f18f983b`) flip the contact-event gate where the part stands
                // and recreate no body, so the pose a fall left the part at
                // survives the flip. This is what keeps the fall-through below
                // from putting a part back at its stored pose because a script
                // in it changed state: the pin's `UpdatePhysicsSubscribedEvents`
                // (5415–5449) subscribes and unsubscribes an actor and never
                // re-places one.
                kept = true;
            } else if same_parts && material_only(&old, &carries_old_gate) {
                materials.extend(
                    old.iter()
                        .zip(&carries_old_gate)
                        .filter(|(was, now)| was != now)
                        .map(|(_, now)| (now.local, now.friction, now.restitution)),
                );
                kept = true;
            } else if same_parts && shape_only(&old, &carries_old_gate) {
                // `JoltPrim.Size` and `Shape` (`JoltPrim.cs` 1141–1168) re-cook
                // the part where it is: a lone part keeps its body and its
                // handle, and a welded part keeps its place in its root's
                // compound, whose rebuild replaces the root's body. The old
                // shape's contacts go with the swap, so what the old geometry
                // was touching is reported no more.
                recook.extend(
                    old.iter()
                        .zip(&carries_old_gate)
                        .filter(|(was, now)| was.shape != now.shape)
                        .map(|(_, now)| *now),
                );
                kept = true;
            } else if same_parts && buoyancy_only(&old, &carries_old_gate) {
                // `JoltPrim.Buoyancy` (`JoltPrim.cs` 1784–1808) rewrites the
                // body's stored value and its gravity factor in place, with a
                // wake: the body stays where the fall left it, as a
                // material-only edit leaves it where it is. The changed pairs
                // go to the worker after the loop, the seam's own unchanged
                // skip answering the roots a handler already forwarded.
                buoyancies.extend(
                    old.iter()
                        .zip(&carries_old_gate)
                        .filter(|(was, now)| was != now)
                        .map(|(_, now)| {
                            (now.local, now.dynamics.map(|d| d.buoyancy).unwrap_or(0.0))
                        }),
                );
                kept = true;
            }
            if kept {
                // The record this root keeps for now is the new descriptor with
                // the gate the worker holds put back, which is `prims` itself
                // where no gate moved and the half of it the dispatch below has
                // not answered for where one did. Writing it here and not after
                // the worker is the bodies claim: the sit route reads this
                // record as the pin reads `PhysActor != null` and a root the
                // worker still holds must not go unread because a gate flip was
                // refused (Q932 review FIX 2).
                scene.physics_placed.insert(root, carries_old_gate);
                if !gates.is_empty() {
                    gate_groups.push((root, gates));
                    gate_deferred.push((root, prims));
                }
                continue;
            }
            remove.extend(old.iter().map(|prim| prim.local));
            // Q932 review, the refused replacement: this root's locals used to
            // leave `Scene::physics_gate_uncertain` here, on the reasoning that
            // the root falls through to the remove-and-place below and the
            // recreate hands the worker the descriptor's gate for every part it
            // places. The reasoning is sound about the place and not about the
            // time. The recreate is a request, and a request the worker's queue
            // is full for answers `Refusal::Full` before its first setter: the
            // old body survives with the gate it was placed with while the record
            // below already claims the descriptor's, the equality test at the top
            // of this loop then finds the two the same and skips the root, and a
            // prim the script resubscribed is silent for the life of the region
            // however live the worker is. So the removal goes and the locals
            // travel — carried in `remove` and `place` and decided on the sync's
            // answer at the match below, which is the one place that knows whether
            // the body was replaced, removed, or left where it was.
            //
            // The bound the old removal gave — a local leaves with the entry that
            // names it, which is what kept the set from growing with dead locals —
            // is what the match now gives it twice over: the locals the descriptor
            // no longer names leave as "the part has left the scene" however the
            // batch went, and the rest leave on the worker's own answer.
            replaced_roots.push(root);
        }
        if !prims.is_empty() {
            scene.physics_placed.insert(root, prims.clone());
            placed_roots.push(root);
            // The pin's `applyDynamics`, read off the mark the door raised: the
            // record's own body is the first half of the test and the route the
            // second half is.
            if held_body || reason == PhysicsDirty::ApplyPhysics {
                repush_roots.push(root);
            }
        }
        place.extend(prims);
    }
    if !materials.is_empty()
        && let Err(error) = physics.set_scene_prim_materials(materials)
    {
        log::error!("ferroan-scene: physics materials: {error}");
    }
    if !recook.is_empty() {
        // The re-cook's own count is the readout for a part the guard refused:
        // `JoltPrim.Size` returns before the assignment, so that part keeps the
        // geometry the worker placed it with while `physics_placed` above already
        // carries the new shape. The warning is what the placement below makes for
        // the same shortfall, so a refused re-cook is not silent.
        let wanted = recook.len();
        match physics.recook_scene_prims(recook) {
            Ok(applied) if applied < wanted => log::warn!(
                "ferroan-scene: {applied} of {wanted} prims re-cooked in place; \
                 the rest keep the geometry the physics scene placed them with"
            ),
            Ok(_) => {}
            Err(error) => log::error!("ferroan-scene: physics re-cook: {error}"),
        }
    }
    if !buoyancies.is_empty() {
        // One seam call per changed part: the buoyancy setter has no batch
        // form, and the changed pairs of one root are its members, bounded
        // by the region's part cap. A refusal is the worker's own
        // `physics.prim-finite` report and note; the log line covers the
        // answers that carry none.
        for (local, value) in buoyancies {
            if let Err(error) = physics.set_scene_prim_buoyancy(local, value) {
                log::error!("ferroan-scene: physics buoyancy: {error}");
            }
        }
    }
    if !gate_groups.is_empty() {
        // Q932: several calls for the pass rather than one per part, because a
        // script's word moving can move several parts' gates at once — a group
        // whose root's script changed state moves every member's — and one seam
        // call per part would be one blocking round trip each
        // (`Physics::with_scene` posts and waits).
        //
        // Q932 review FIX 2: the chunks are the frame's own and the seam's bound
        // is not. `physics.contact-batch` counts the scene's **body slots** and
        // the entries count **parts**, and a welded child takes an entry without
        // taking a slot: two prims welded and two more placed under
        // `[Jolt] MaxBodies = 4` is four entries against three slots, every one
        // of which the worker answers on its own, and one batch of the four was
        // refused whole before any setter ran. The chunks below cover every
        // changed part at the bound and split one root's parts across them when
        // the root is longer than the bound, because a linkset of more parts
        // than the bound is one body to the placement and more entries to this:
        // refusing to split it would leave that linkset unsubscribed for the
        // life of the region, which is the shortfall the review names.
        /// One call's worth of the batch: the `(local, wants)` entries it carries
        /// and the roots of those parts in first-touched order. The two travel
        /// together because the seam answers a count and not a list, so the roots
        /// are the only handle the pass has on which parts a chunk spoke for, and
        /// a root is held back or recorded as answered as one and not per entry.
        type GateChunk = (Vec<(u32, bool)>, Vec<u32>);
        let cap = physics.contact_event_batch_cap().max(1);
        let wanted = gate_groups
            .iter()
            .map(|(_, parts)| parts.len())
            .sum::<usize>();
        let mut chunks: Vec<GateChunk> = Vec::new();
        let mut entries: Vec<(u32, bool)> = Vec::new();
        let mut roots: Vec<u32> = Vec::new();
        // The chunk's roots in first-touched order, and the same set for the
        // membership test. The set is not decoration: a region whose every part
        // has a handler is 65,535 roots of one part each, and a `contains` scan
        // of the order-carrying vector per part makes that pass quadratic in
        // exactly the way `sync_prims`'s own note at its `touched` set rules
        // out. The set holds no order of its own; `roots` carries it, as there.
        let mut in_chunk: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        for (root, parts) in gate_groups {
            for part in parts {
                if entries.len() == cap {
                    chunks.push((std::mem::take(&mut entries), std::mem::take(&mut roots)));
                    in_chunk.clear();
                }
                entries.push(part);
                if in_chunk.insert(root) {
                    roots.push(root);
                }
            }
        }
        if !entries.is_empty() {
            chunks.push((entries, roots));
        }
        let mut applied = 0usize;
        // The roots of the chunks the worker did **not** answer whole. A root is
        // in here when any chunk carrying it was refused or answered short, which
        // is not the same as its parts being uncertain: FIX 4's `vouched` set
        // below says which parts are, and the retry mark at the end of the block
        // reads the two together so a root every part of which the worker took is
        // not marked for a resend it does not need. Sets and not vectors for the
        // same reason as `in_chunk`: the tests below read each of them once per
        // deferred root, and the deferred roots are the pass's whole placed set
        // in the case that fills both.
        let mut held: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        // Q932 review FIX 4: of the entries the chunks carried, the **locals**
        // the worker provably holds at the gate this pass asked for, and not the
        // roots those parts belong to. A root is too coarse a unit for the
        // record the pass writes, because a root's parts do not travel as one:
        // they are chunked at the bound, so a linkset longer than the bound has
        // parts in two chunks, and a short answer applies the entries the worker
        // holds and not the ones it does not while the setter runs over every
        // entry. A root that was in both kinds of chunk then has parts the
        // worker moved and parts it did not, and the record written for the whole
        // root cannot say which is which.
        //
        // The review's measurement is exactly that shape. Four subscribed parts
        // over three slots, the first chunk carrying two solos and a welded
        // linkset's root and answered, the request queue filled before the
        // child's chunk and refused; the record then kept the old gate for every
        // part of the linkset while the worker held the new one for its root. The
        // script's word came back to its previous value, the equality test at the
        // top of this loop compared the record against the descriptors and found
        // them the same, and the root was skipped: the frame reported the
        // linkset subscribed and the worker's own gate for its root read false,
        // so the linkset's body was told of no continuing pair for the life of
        // the region. Pin10 has no such test — `SceneObjectGroup.aggregateScriptEvents`
        // (3118-3125) walks every part when the root's masked events change and
        // `SceneObjectPart.UpdatePhysicsSubscribedEvents` (5415-5449) re-derives
        // and re-applies each one, subtracting the handler before it adds it — so
        // what the record has to carry is what the worker holds, part by part.
        //
        // Bounded by the placed set: these are locals of the roots this pass
        // built gate groups for, and those come off `physics_placed`, which
        // `physics.scene-bodies` caps on bodies. It adds no bound of its own and
        // no limit id goes with it, for the reason FIX 3's mark below gives.
        let mut vouched: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        // Of the same entries, the locals the chunks **carried** to the worker at
        // all. The retry mark needs the difference between this set and `vouched`,
        // because not every part of a deferred root travels: `gates` carries the
        // parts whose gate moved and that root's uncertain locals, and a part of
        // the root in neither never leaves this thread, so it is in neither set
        // and a `vouched` test over the whole descriptor reads it as unanswered.
        // It is not. Its gate did not move and it was not in doubt, so the blend
        // below writes its record at the gate it stands at whether or not anything
        // was confirmed for it, and the next derivation finds nothing to move —
        // which is the frame the mark exists to skip. `asked` is what tells a part
        // the worker never saw from one it saw and did not answer. Bounded by the
        // placed set for the reason `vouched` gives: one entry per part the pass
        // sent, and those are parts of the roots `physics.scene-bodies` caps.
        let mut asked: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        // Of the same entries, the locals the worker answered **holds no body
        // for**: the read answered `None` and the probe below answered `Missing`.
        // A gate is a property of a body, so a local under it holds none has no
        // gate to confirm and no write left to confirm — the body a later sync
        // places takes the descriptor's gate as it places it (`carry_wants`,
        // `JoltPrim.cs` 650–651's re-apply), which is the next time this set
        // could have an answer to change. The retry mark has to tell them from
        // the locals the worker did not answer for at all, and a root every asked
        // local of which is vouched or absent has nothing left to retry. Marking
        // it would spend a frame, a chunk, a read and a probe per frame for the
        // life of the claim to send a post the worker answers `Missing` to every
        // time. The claim is the Q199a residue a live worker's refusal leaves —
        // the record names a part the worker holds no body for — and it stands
        // until the part is placed again. Bounded by the placed set for the
        // reason `asked` gives, and it adds no bound of its own.
        let mut absent: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        let mut refused = false;
        // Whether a refusal this pass took came from a worker whose thread is
        // gone. One chunk's answer settles it either way — a disconnected channel
        // stays disconnected — so this is an `or` and not a last write.
        let mut gone = false;
        for (batch, batch_roots) in chunks {
            let count = batch.len();
            asked.extend(batch.iter().map(|(local, _)| *local));
            // The copy is for the short-answer arm below, which has to ask about
            // the chunk's own entries after the call has taken them. The block
            // runs only where a gate moved and a chunk is at most the bound, so
            // this is not a per-frame cost.
            let answer = physics.set_scene_prim_contact_events(batch.clone());
            match answer {
                Ok(found) if found >= count => {
                    applied += found;
                    vouched.extend(batch.iter().map(|(local, _)| *local));
                }
                // An entry naming a local the scene holds neither as a part nor
                // as a welded child is not counted, so a short answer means the
                // setter ran over every entry and applied the ones the scene
                // holds and not the ones it does not. Which is which a count does
                // not name, so this asks — and it asks in one round trip:
                // [`Physics::scene_prim_states`] answers a local the scene does
                // not hold with `None`, which is the question
                // `reconcile_placed` puts to the same call after a sync that
                // placed fewer than it asked for, and a local it answers `Some`
                // for is one the setter wrote, the setter's three answers being
                // `Applied`, `Unchanged` and `Missing` and only the last a local
                // it does not hold.
                //
                // A local the read answers `None` for is asked about once more on
                // its own, because the two doors are not provably the same: the
                // readout's welded-child branch takes the root's compound part,
                // and a recreate leaves that `None` for a root toggled to
                // non-physical while its `children` stay put, so a child of such
                // a root is one the setter writes and the readout does not answer.
                // The probe is the setter the chunk already ran and it is
                // idempotent, the setter counting an entry whose gate already
                // stood at the value asked for as found — and it is one per
                // unheld local and not one per entry, so a chunk at the bound
                // with one phantom in it costs one read and one probe rather than
                // the bound's worth of probes.
                //
                // The worst case of that is the whole chunk, and it is reachable:
                // every entry of a placement the queue refused while it was full
                // names a local the worker holds no body for, the read answers
                // `None` for each and the probe runs once for each, so a chunk at
                // the bound costs the bound's worth of posts on top of the chunk
                // itself. The retry mark drives the root again next frame and the
                // cost repeats for as long as the desync stands, which is the cost
                // this entry discloses and points at `docs/found/Q932.md` for:
                // the root re-derives every frame and logs per chunk per frame.
                // It is bounded and not a new bound: every local probed here is
                // an entry of a chunk `physics.contact-batch` already took, so
                // the count is at that id's figure and no second limit row goes
                // with it.
                //
                // A read the worker refuses vouches nothing from the chunk, as an
                // `Err` below does: the record keeps the gate the worker was
                // placed with and the retry mark drives it again. FIX 4's half of
                // the answer, and not the whole of it, which is what FIX 5 adds:
                // a record keeping the old gate drives a retry only while the
                // descriptor still differs from it, and a script whose word comes
                // back to its previous value puts the two back together. So the
                // refused read leaves every local of the chunk in
                // `Scene::physics_gate_uncertain`, and the loop above sends those
                // parts whatever gate stands for them.
                Ok(found) => {
                    applied += found;
                    held.extend(batch_roots);
                    refused = true;
                    let locals: Vec<u32> = batch.iter().map(|(local, _)| *local).collect();
                    match physics.scene_prim_states(&locals) {
                        Ok(states) => {
                            for ((local, wants), state) in batch.iter().zip(&states) {
                                if state.is_some() {
                                    vouched.insert(*local);
                                    continue;
                                }
                                // The readout answers nothing for this one, which
                                // leaves the probe as the only answer on whether
                                // the setter wrote it.
                                match physics.set_scene_prim_contact_events(vec![(*local, *wants)])
                                {
                                    Ok(1) => {
                                        vouched.insert(*local);
                                    }
                                    // The scene holds the local neither as a part
                                    // nor as a welded child, so the setter wrote
                                    // nothing for it and no write of it is left
                                    // to confirm. FIX 5 drops it from the
                                    // uncertain set if an earlier pass left it
                                    // there, which is what keeps a phantom out of
                                    // the set for good rather than resending it
                                    // for the life of the region: the answer is
                                    // the worker's and not the frame's, the scene
                                    // having named the local neither as a part nor
                                    // as a welded child. It is `absent` as well,
                                    // which is the retry mark's half of the same
                                    // fact: the local holds no body, so the root
                                    // owes it no gate and a pass that marks the
                                    // root would resend this post every frame for
                                    // the life of the claim.
                                    Ok(_) => {
                                        absent.insert(*local);
                                        gate_became_confirmed(scene, std::iter::once(*local));
                                    }
                                    // The probe is refused, and that is the
                                    // read's own refusal one entry later: the
                                    // setter ran over this one too, the write may
                                    // have landed, and nothing says it did.
                                    Err(_) => {
                                        gate_became_unconfirmed(scene, std::iter::once(*local));
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            log::error!(
                                "ferroan-scene: physics contact subscriptions: which parts the \
                                 worker holds: {error}"
                            );
                            // Q932 review FIX 5: this read is the only place that
                            // says which of the batch's entries the setter wrote,
                            // and a refused one says nothing at all — the record
                            // below keeps the gate the worker was placed with for
                            // every part of it, some of which the worker has in
                            // fact taken. So every local of the batch stays
                            // uncertain until the worker confirms a write for it,
                            // and the retry mark below drives exactly that.
                            gate_became_unconfirmed(scene, locals.iter().copied());
                        }
                    }
                }
                Err(error) => {
                    // Nothing ran. The batch is refused before the first setter —
                    // the admission and the post both answer before any entry is
                    // written — so no local of it is vouched and the record below
                    // keeps the gate the worker was placed with for all of them.
                    log::error!("ferroan-scene: physics contact subscriptions: {error}");
                    held.extend(batch_roots);
                    refused = true;
                    gone |= worker_is_gone(&error);
                }
            }
        }
        if refused {
            log::warn!(
                "ferroan-scene: {applied} of {wanted} prims changed their contact subscription \
                 in place; the rest keep the gate the physics scene placed them with"
            );
        }
        // Q932 review FIX 5: a part the worker confirmed in this pass leaves the
        // uncertain set, which is the half of the review's rule that ends the
        // retry — the record now says what the worker holds, so the next pass's
        // diff finds the move the part owes and nothing is sent again for a
        // confirmation the worker already gave. Guarded on the set being
        // non-empty because it is empty on every pass but the ones after a
        // refused read, and `vouched` holds the whole placed set on the ordinary
        // one, which a walk over it would be for nothing. The intersection is
        // collected because the set is `Scene`'s and `gate_became_confirmed` takes
        // `Scene` by reference: the rule is the same one the four placements call
        // it by, and not a `retain` that removes in place.
        if !scene.physics_gate_uncertain.is_empty() {
            let settled: Vec<u32> = scene
                .physics_gate_uncertain
                .intersection(&vouched)
                .copied()
                .collect();
            gate_became_confirmed(scene, settled);
        }
        // A gate is recorded as applied where the worker answered for **that
        // part**, and keeps the gate the worker was placed with where it did
        // not. The unit is the part and not the root (FIX 4 above): what this
        // writes is the frame's claim about what the worker holds, so that the
        // next pass's diff re-derives exactly the moves the worker has not taken
        // and skips nothing it has. A root the worker answered whole is written
        // with every part's new gate, a root it refused keeps the record the loop
        // wrote, and a root whose parts travelled in both kinds of chunk gets the
        // two halves of each — which is the case the review measured and the one
        // a per-root test cannot write. That is the whole of the second half of
        // the FIX: the first half keeps a batch inside the bound, and this half
        // keeps a batch the bound does refuse, or a worker that is gone, from
        // becoming a subscription the region never recovers.
        for (root, prims) in &gate_deferred {
            // `old` is the record the loop above wrote for this root — the new
            // descriptor with every part's gate put back to what the worker
            // holds — and `prims` is the same descriptor with the gates this pass
            // asked for. The two are the same parts in the same order, which
            // `same_parts` and the zip that built `old` establish, so the blend
            // below is per part and takes the non-gate fields from `prims`
            // exactly as `carries_old_gate` did.
            let blended = scene.physics_placed.get(root).map(|old| {
                old.iter()
                    .zip(prims)
                    .map(|(was, now)| ferroan_physics::ScenePrim {
                        wants_contact_events: if vouched.contains(&now.local) {
                            now.wants_contact_events
                        } else {
                            was.wants_contact_events
                        },
                        ..*now
                    })
                    .collect::<Vec<ferroan_physics::ScenePrim>>()
            });
            if let Some(blended) = blended {
                scene.physics_placed.insert(*root, blended);
            }
        }
        // Q932 review FIX 3: keeping the old gate is half of a retry, and the
        // other half is that anything looks at the root again. Both marks a pass
        // lives on are spent by now — `refresh_contact_subscriptions` took the
        // script thread's one-shot word and the loop above took the dirty roots
        // — so an unmarked root is a root the frame never looks at again while
        // the script's state stands still, and the subscription is lost for the
        // life of the region however live the worker is. That is the review's
        // measurement: the request queue full for the subscription pass, the
        // queue drained, four ordinary frame handoffs, and the falling prim at
        // 1.5000 m against a placement of 3 m with **zero** deliveries in 120
        // heartbeats. The contact happened and nobody was told.
        //
        // Marking the held roots is the retry's drive, and it is the frame's own
        // mark and not a second queue of pending gates, so no bound is added and
        // no limit id goes with it: the roots a pass can name here are the roots
        // it built gate groups for, which come off the placed set `physics.scene-bodies`
        // caps on bodies, and the mark set is the store's own and every mark in it
        // already names a root of the region. The next pass re-derives from the
        // store and the script's live words rather than from anything this pass
        // remembered, so a word that moved while the queue was full is carried, a
        // word that moved back is sent wherever the worker did not take the move
        // away (Q932 review FIX 4, which is what makes that sentence true of a
        // part the worker did answer for as well as of one it did not), and a
        // root the region removed in between answers no prims and leaves nothing
        // marked. The refusal being retried against is already counted, under
        // `physics.request-queue`, by the post that took it.
        //
        // A root every part of which the worker answered is left out: its record
        // was written above with the gates the worker holds, so the next pass's
        // diff finds nothing to move and the mark would spend a frame to send a
        // post the diff then skips. "Answered" is over the parts the chunks
        // **carried** and not over every part of the root, which is what the test
        // below reads off `asked` and not off `vouched` alone: `gates` carries the
        // parts whose gate moved and the root's uncertain locals, so a part of a
        // linkset that is in neither never left this thread, and the blend above
        // writes its record at the gate it stands at without anything having been
        // confirmed for it. A `vouched` test over the whole descriptor calls that
        // part unanswered, and a root holding one is re-marked every frame its
        // other parts stay in a chunk the worker answers short.
        //
        // And a part the worker answered **holds no body for** is left out as
        // well, on `absent` and not on `vouched`: it was answered, and the answer
        // is that there is nothing under it to carry a gate. The record still
        // claims the gate the part was placed with and the descriptor still asks
        // for the script's, so the diff re-derives the move every pass and sends
        // it, the setter answers `Missing`, and the loop closes for as long as the
        // claim stands — a frame, a chunk, a read and a probe per frame to resend
        // a post whose answer cannot change. `absent` is what ends it, and the
        // claim is corrected by the next sync that places the part, which takes
        // the descriptor's gate with it.
        //
        // A gone worker is the one exception, and it is the record's own rule
        // (`worker_is_gone`, which the placement sync's error arm reads for the
        // claim retraction): the thread's channel is disconnected, no capacity
        // comes back, and a re-mark would spend a frame and an error line per
        // chunk for the life of the region to send a post that cannot land.
        if !gone {
            let pending: Vec<u32> = gate_deferred
                .iter()
                .filter(|(root, _)| held.contains(root))
                .filter(|(_, prims)| {
                    prims.iter().any(|prim| {
                        asked.contains(&prim.local)
                            && !vouched.contains(&prim.local)
                            && !absent.contains(&prim.local)
                    })
                })
                .map(|(root, _)| *root)
                .collect();
            if !pending.is_empty() {
                scene.objects.mark_subscription_refresh(&pending);
            }
        }
    }
    if remove.is_empty() && place.is_empty() {
        return;
    }
    let wanted = place.len();
    let place_locals: Vec<u32> = place.iter().map(|prim| prim.local).collect();
    // The batch's locals in the two halves the rule reads, taken before
    // `sync_scene_prims` moves both lists. `departed` is what the record claimed
    // the worker held and the descriptor no longer names — a part that left the
    // scene, or a child that left its linkset. `surviving` is what both lists
    // name: the parts being re-created, and the only locals of the batch a
    // refusal can leave with a body the record claims at a gate the worker may
    // not hold. A local in `place` and not in `remove` is neither, and needs no
    // decision either way — the record claimed no body for it, so a batch that
    // ran nothing leaves no body under it, and a batch that placed it handed the
    // descriptor's gate to the body it placed.
    //
    // Both are computed only where a root fell through at all, which is the
    // common case's absence: a pass whose roots every one matched the record or
    // were new posts nothing here and both lists stay empty.
    let mut departed = Vec::new();
    let mut surviving = Vec::new();
    if !remove.is_empty() {
        let placing: std::collections::BTreeSet<u32> = place_locals.iter().copied().collect();
        for local in &remove {
            if placing.contains(local) {
                surviving.push(*local);
            } else {
                departed.push(*local);
            }
        }
    }
    // The part has left the scene, on every answer and on every refusal alike.
    // The record above was rewritten without these locals — `place` is what it is
    // written from, and a root every one of whose parts left loses its entry — so
    // nothing claims a gate for them, no descriptor asks for one again, and the
    // worker holding the body an earlier sync placed under it is the worker
    // holding a part the store no longer has. This is the rule's third exit and
    // not an answer of the worker, and it is the exit that keeps the set bounded
    // by the record when the batch the local travelled in was refused.
    gate_became_confirmed(scene, departed.iter().copied());
    // Whether the worker answered the placement, which is what the re-push
    // below waits for: a body the sync placed starts with the worker's own
    // zero vector, and the stored pair has to be pushed into it. An `Err`
    // leaves it false — a sync the stopped worker did not answer vouches for
    // no bodies, and the claims the error arm retracts go with them.
    let mut placed_ok = false;
    match physics.sync_scene_prims(remove, place) {
        Ok(placed) if placed < wanted => {
            log::warn!("ferroan-scene: {placed} of {wanted} prims are in the physics scene");
            // The shortfall names parts the worker refused — a non-finite or
            // non-positive size, a cook that failed, the body table's cap —
            // and the record above claims them all. Correct it to the
            // worker's own answer for the batch (Q199a).
            //
            // Q932 review: the sync ran, so every local it was only asked to
            // remove has no body under it and the read is the witness for the
            // ones it placed. `reconcile_placed` answers whether its read did.
            // A read that answered settles the batch, the `Some` locals at the
            // gate the sync placed them with and the `None` ones as locals
            // holding no body; a read the worker refused names nothing, so the
            // locals it was to settle stay unconfirmed and their roots are
            // marked, which is the retry the refusal owes.
            if reconcile_placed(physics, scene, &placed_roots, &place_locals) {
                gate_became_confirmed(scene, place_locals.iter().copied());
            } else {
                gate_became_unconfirmed(scene, place_locals.iter().copied());
                gate_marked_for_retry(scene, &placed_roots);
            }
            placed_ok = true;
        }
        Ok(_) => {
            // Every removal ran and every prim the loop reached was placed, so
            // every local of the batch holds a body at the gate the record claims
            // for it — the departed ones holding no body at all.
            gate_became_confirmed(scene, place_locals.iter().copied());
            placed_ok = true;
        }
        Err(error) => {
            log::error!("ferroan-scene: physics prims: {error}");
            // Only an answer that means the worker is gone takes the batch's
            // claims back: a sync the stopped worker did not answer leaves
            // the frame nothing to vouch with, and the sit route reads those
            // parts as the pin reads a part with no actor. Every other error
            // is one a live worker gave — the request queue's `Refusal::Full`
            // among them — and the claims stay, because the worker may still
            // hold the bodies an earlier sync placed under these locals: a
            // dropped claim sends those parts' sits down the pin's no-actor
            // branch for good, and the entry — the `remove` list the part's
            // next change sends — goes with it. A claim on a root this call
            // did not touch stays as it was either way; the queries those
            // parts' sits would post are answered by the stopped worker's
            // refusal and dropped, which is the record's own disclosed arm
            // (`physics_sit.rs`'s module note).
            if worker_is_gone(&error) {
                for root in &placed_roots {
                    scene.physics_placed.remove(root);
                }
                // The worker is gone, so no answer can ever name any local of
                // the batch. They leave with the claims, which is the rule's
                // second exit and not a confirmation of anything: the bodies
                // went with its thread, and the record above claimed gates for
                // parts it holds none of.
                gate_became_confirmed(scene, place_locals.iter().copied());
            } else {
                // A live worker refused the batch — the request queue's
                // `Refusal::Full` among them — and nothing ran in it. The old
                // bodies are where they were, at the gates they were placed
                // with, while the record above claims the descriptor's for every
                // part it places and the equality test at the top of the loop
                // takes them for the same from the next frame on. So every local
                // that may still have a body is unconfirmed, the ones that were
                // not in the set before included, and their roots are marked so
                // the next frame sends the gate the script wants — the gate it
                // wants now, whether or not it equals the record.
                gate_became_unconfirmed(scene, surviving.iter().copied());
                gate_marked_for_retry(scene, &replaced_roots);
            }
        }
    }
    if placed_ok {
        // The re-push of the stored pair into the bodies just placed (Q464):
        // `SceneObjectPart.AddToPhysics` 5136–5148 assigns `pa.Force = Force;`
        // and `pa.Torque = Torque;` on a new root actor, and the vectors
        // survive a body recreate because they live on the part (404–405) and
        // not on the body. The pin makes that assignment inside two guards and
        // the loop makes both of them.
        //
        // The first guard is the hand-off's own `applyDynamics`, which is *not*
        // the part's physics flag and not the record on its own. The pin has two
        // `AddToPhysics` callers and they disagree about a root with no actor
        // before. `ApplyPhysics` passes `isPhysical` for it (2360), so that route
        // gives the pair to a physical root whether or not the wear left it an
        // actor, and the ground detach is exactly that route
        // (`AttachmentsModule.cs` 882), running after `AttachToAgent` removed the
        // actor at 1138–1142: the pair comes off the part again onto the body the
        // detach places. `UpdatePrimFlags`' missing-actor arm passes `false`
        // (4990–4992), so a root whose body an earlier sync took away through any
        // other route is placed again with nothing pushed into it and its new body
        // starts at the worker's zero vector while `llGetForce` goes on answering
        // the part. The mark carries which of the two ran ([`PhysicsDirty`]) and
        // `repush_roots` above reads it beside the record. The physics bit below
        // is the hand-off's `isPhysical`, which both callers pass the part's
        // physics flag to (2350, 4992) and so is one test either way.
        //
        // The second is the vehicle test at 5143: a root whose
        // `m_vehicleParams` exists with a type other than `TYPE_NONE` keeps its
        // own forces, and the pin's step returns while the vehicle is active
        // (`JoltPrim.cs` 1916–1919). Ferroan's worker holds no vehicle
        // controller for that body, so a pair pushed here would be the only
        // thing moving it.
        //
        // The roots the keep, re-cook and buoyancy branches above left out are
        // not re-pushed: those branches keep the worker's entry and its
        // `ScriptState` together — `remove_prim` takes the state with the
        // entry, and these branches remove nothing.
        for root in &repush_roots {
            let Some(prims) = scene.physics_placed.get(root) else {
                continue;
            };
            let Some(root_prim) = prims.iter().find(|prim| prim.local == *root) else {
                continue;
            };
            // `ApplyPhysics`'s `applyDynamics` is `isPhysical` (2360), so a root
            // placed without dynamics is not given the pair either.
            if !root_prim.physical {
                continue;
            }
            if scene.objects.root_is_vehicle(*root) {
                continue;
            }
            let force = scene.objects.root_script_force(*root);
            let torque = scene.objects.root_script_torque(*root);
            if force == [0.0; 3] && torque == [0.0; 3] {
                // No overlay entry is nothing stored to re-push, and a new
                // body's zero vector is that pair already.
                continue;
            }
            // `local` false, as the pin's property route is. `pa.Force = Force`
            // reaches `JoltPrim.Force`'s setter, which stores the region-axes
            // vector and clears `_forceLocal` (`JoltPrim.cs` 1898, 1848), and
            // the step then applies it in region axes (1930–1933). A local pair
            // therefore stops turning with the body across a recreate on both
            // servers: the overlay holds no flag to carry across it.
            if let Err(error) = physics.set_scene_prim_script_force(*root, force, false) {
                log::error!("ferroan-scene: the stored force did not reach the new body: {error}");
            }
            if let Err(error) = physics.set_scene_prim_script_torque(*root, torque, false) {
                log::error!("ferroan-scene: the stored torque did not reach the new body: {error}");
            }
        }
        // Q889's review FIX 2: the spins the omega rule owed to the roots this
        // synchronization has just placed as dynamic. The pin needs no pass of
        // its own, because its flag rule turns the actor physical **inside** the
        // rule (`SceneObjectPart.cs` 5004 over 2541, `JoltPrim.IsPhysical`
        // 1368-1400 and its `RecreateBody` at 1399) and the omega rule that runs
        // after it in the same call (`LSLSystemAPI.cs` 8068) writes
        // `actor.RotationalVelocity` (`SceneObjectPart.cs` 1118) onto a body that
        // is already dynamic. Here the record the rule read held the static body,
        // and the placement above replaced it — the retained motion going with
        // the entry `sync_prims` removes — so the spin the script wrote would be
        // lost. Sending it here is the pin's order: the body holds the spin before
        // the step runs, and before the ray, water and inertia passes below the
        // hand-off reads the bodies.
        //
        // The roots are the ones this call placed: `placed_roots` holds every root
        // whose record it wrote, and the keep, re-cook and buoyancy branches left
        // out are bodies an earlier sync vouched for, which an earlier sync would
        // have sent the owed spin to already. The dynamic test is the root's own
        // prim's flag, as the re-push above reads it. A root the worker refused
        // keeps its owed value — nothing was sent, and `reconcile_placed` has
        // taken its claim back — and a vehicle root is not skipped here, unlike
        // the re-push above: the pin's 1115-1119 gates the actor write on the
        // actor, its physical state and the root test and on nothing else, and
        // the vehicle test at 5143 belongs to `AddToPhysics`' force pair alone.
        for root in &placed_roots {
            let dynamic = scene
                .physics_placed
                .get(root)
                .and_then(|prims| prims.iter().find(|prim| prim.local == *root))
                .is_some_and(|prim| prim.physical);
            if !dynamic {
                continue;
            }
            let Some(omega) = scene.objects.take_owed_spin(*root) else {
                continue;
            };
            if let Err(error) = physics.set_scene_prim_angular(*root, omega) {
                log::error!("ferroan-scene: the owed spin did not reach the new body: {error}");
            }
        }
    }
}

/// Whether a failed physics call means the worker is gone: the post found
/// the thread's channel disconnected, or the thread died before it answered.
/// `Physics`'s `with_scene` maps the closed reply channel to
/// `Refused(Refusal::Stopped)` (`ferroan-physics`'s `thread.rs`), so this
/// one variant is both answers a stopped worker gives. Every other error is
/// one a live worker gave — the 256-deep request queue's `Refusal::Full`
/// among them — and the bodies an earlier sync placed under the batch's
/// locals may still be there, which is why the record's two error arms take
/// claims back on this answer alone (docs/found/Q199a.md carries the choice
/// and the measurement that no public call makes a live worker refuse a
/// scene call, so the keep side has no drive from `ferroan-scene`).
fn worker_is_gone(error: &ferroan_physics::NativeError) -> bool {
    matches!(
        error,
        ferroan_physics::NativeError::Refused(Refusal::Stopped)
    )
}

/// A local's contact-event gate has **become unconfirmed**: the frame asked the
/// worker for a gate and nothing has answered yet on whether the write landed,
/// so [`Scene::physics_placed`]'s claim for that local may be a gate the worker
/// does not hold.
///
/// This and [`gate_became_confirmed`] carry the one rule the unconfirmed gate
/// runs on, and every path in [`sync_prim_bodies`] that changes a gate calls
/// them instead of inserting into or removing from [`Scene::physics_gate_uncertain`]
/// where its request is built:
///
/// **A local leaves the set only on an answer of the worker** — a chunk answered
/// whole, a per-part probe answering `1`, a placement the sync placed, or a
/// confirmation read answering `Some` or `None` for it — **or when the worker is
/// gone**, whose thread cannot answer anything at all, **or when the part has
/// left the scene**, whose body the sync removed and whose gate no descriptor
/// asks for again. **Never when a request is merely built or submitted.** A
/// request answers a count, and a count does not name the local the write landed
/// on, so the four posts that carry a gate — the chunk, its confirmation read,
/// the placement, and the re-cook that replaces a body — are each built on this
/// thread before any of them is posted, and the frame's own claim for the local
/// is written while they are. The locals a pass's fall-through carries therefore
/// travel to the [`Physics::sync_scene_prims`] match and are decided on its
/// answer, and not where the request is assembled.
///
/// Bounded as [`Scene::physics_gate_uncertain`] is, for the reason its own note
/// gives and the one `docs/limits/physics.contact-batch.md` carries: every local
/// here is a local of a root the record holds, and the record is what
/// `physics.scene-bodies` caps on bodies. The refused replacement adds no bound
/// of its own and no limit id goes with it — the locals it takes are ones the
/// record already claimed for those roots, and the roots [`gate_marked_for_retry`]
/// names are the store's own.
fn gate_became_unconfirmed(scene: &mut Scene, locals: impl IntoIterator<Item = u32>) {
    scene.physics_gate_uncertain.extend(locals);
}

/// The other half of the same rule: a local's gate **is confirmed**, the worker
/// having answered for it, so what [`Scene::physics_placed`] claims for that
/// local is what the worker holds and the next pass's diff can trust it to be
/// the same. Four answers of the worker confirm a local, and this is called for
/// all four; two more exits are not answers and are written after them.
///
/// * A chunk answered whole: every entry of it had a body, and the setter wrote
///   the gate the pass asked for.
/// * A per-part probe answering `1`, the same setter over one entry.
/// * A placement the sync placed, or one a short answer's read answered `Some`
///   for: `sync_prims` removes every local of the batch before it places any, and
///   a body it places takes the placed descriptor's stored gate
///   (`carry_wants`, `JoltPrim.cs` 650–651's re-apply), so the body that exists
///   under that local holds the gate the record now claims for it.
/// * A read answering `None` for a local the worker holds no body for at all.
///   That is an answer of the worker and not a silence: with no body under the
///   local there is no gate to be wrong about, and dropping the local is what
///   ends the retry instead of leaving its root marked for a gate nobody can
///   take. A read that was **refused** is not this — it names nothing, and the
///   locals it was to settle stay unconfirmed until one does.
///
/// A gone worker confirms the batch's locals together with the claims it takes
/// back: its thread is disconnected, no capacity comes back, and no answer can
/// ever name any of them.
///
/// And a part the descriptor no longer names goes through this function on the
/// rule's third exit and not on an answer at all. It has left the scene, the
/// record is rewritten without it, nothing claims a gate for it and no descriptor
/// asks for one again, so it leaves however the batch went — the sync removed the
/// body under it, or is going to, or never had one. It is what keeps the set
/// bounded by the record when the batch the local travelled in was refused.
///
/// One thing is not an answer and never calls this. A request being built or
/// submitted is the frame's own act, and [`Physics::sync_scene_prims`]'s count
/// is how many prims it placed without naming which — which is the whole of why
/// the locals travel to the match and are not settled where the request is
/// assembled.
fn gate_became_confirmed(scene: &mut Scene, locals: impl IntoIterator<Item = u32>) {
    for local in locals {
        scene.physics_gate_uncertain.remove(&local);
    }
}

/// The retry the refusal owes: the roots whose locals
/// [`gate_became_unconfirmed`] just took are marked, so that the next pass looks
/// at them. FIX 3's mark is the same drive for the gate batch's own refusals and
/// for the reason it gives; this one is for the placement's, whose roots are not
/// among `gate_deferred` — a root the sync removes and places again builds no
/// gate group at all — and a root nobody marks is a root the frame never looks
/// at again while the script's state stands still, the part kept at the gate the
/// worker was placed with for the life of the region.
///
/// The mark set is the frame's own and every root in it is a root of the region,
/// so no bound is added and no limit id goes with it, for the reason FIX 3's
/// gives. The roots it names are the roots of the batch's locals: the ones the
/// record claimed the worker held, for a refusal that ran nothing, and the ones
/// the sync was to place, for a short answer whose read was refused.
fn gate_marked_for_retry(scene: &mut Scene, roots: &[u32]) {
    if roots.is_empty() {
        return;
    }
    scene.objects.mark_subscription_refresh(roots);
}

/// The placement record corrected to the worker's own answer (Q199a): each
/// root's entry keeps only the locals whose [`Physics::scene_prim_states`]
/// read is `Some` — the body the worker holds, a lone part or a welded child
/// alike — and an entry the worker left empty goes. An entry that keeps some
/// of its locals stays: the refused part's claim goes and the held part's
/// survives beside it, which is a mixed batch's whole correction. A read the
/// worker cannot answer because it is gone drops the whole batch's claims,
/// as the unanswered sync itself does: the frame counts a part as having an
/// actor only when the worker really holds its body, and an unread worker
/// holds nothing the frame can vouch for. A read a live worker refused keeps
/// them, on `worker_is_gone`'s reason — the worker may still hold the bodies
/// the sync placed — until the next correction.
///
/// `pub(super)` as every other item of this module is, and not private: the
/// read this function makes is the one a stopped worker cannot answer, and a
/// test drives that arm through the real handle rather than through a
/// stand-in, which needs the function and not only its caller.
///
/// The answer is whether the **read** answered, and that is the caller's half of
/// the unconfirmed gate's rule: this read is the only witness the short answer
/// has on which of the batch the worker holds, so `true` settles every local of
/// it — the `Some` ones at the gate the sync placed them with and the `None`
/// ones as locals holding no body — and `false` leaves the batch's placed locals
/// unconfirmed until a read does name them ([`gate_became_unconfirmed`],
/// [`gate_became_confirmed`]).
pub(super) fn reconcile_placed(
    physics: &Physics,
    scene: &mut Scene,
    placed_roots: &[u32],
    locals: &[u32],
) -> bool {
    let held: std::collections::HashSet<u32> = match physics.scene_prim_states(locals) {
        Ok(states) => locals
            .iter()
            .zip(&states)
            .filter(|(_, state)| state.is_some())
            .map(|(local, _)| *local)
            .collect(),
        Err(error) => {
            log::error!("ferroan-scene: physics prim states: {error}");
            // The sync's own narrowing: only a gone worker takes the batch's
            // claims back, and a live worker's refusal leaves them standing
            // until the next correction.
            if worker_is_gone(&error) {
                for root in placed_roots {
                    scene.physics_placed.remove(root);
                }
            }
            return false;
        }
    };
    for root in placed_roots {
        let empty = match scene.physics_placed.get_mut(root) {
            Some(prims) => {
                prims.retain(|prim| held.contains(&prim.local));
                prims.is_empty()
            }
            None => true,
        };
        if empty {
            scene.physics_placed.remove(root);
        }
    }
    true
}

/// Bring the worker's prims up to date, then hand it the new camera rays.
pub(super) fn hand_to_physics(physics: &Physics, scene: &mut Scene) {
    // Q932: before the diff, so a pass that a running script's subscription word
    // moved marks the placed roots and the diff below re-derives them. The pin
    // re-derives inside the script's own call; here the word is published on the
    // script thread and taken on this one, which is a frame later at the most
    // and never a stale gate (`SharedRuntime::take_subscription_change`).
    refresh_contact_subscriptions(scene);
    sync_prim_bodies(physics, scene, false);
    apply_complexity_refusals(physics, scene);
    submit_camera_rays(physics, scene);
    submit_scene_water(physics, scene);
    submit_inertia(physics, scene);
    // Q199a: the sit queries the viewer's route queued, posted and the answers
    // already landed run here too. The frame thread never waits for a sit ray —
    // `sit_ray_post` is `JoltScene.SitAvatar`'s `FireAndForget` without the wait
    // — so the pass posts and drains on this turn and nothing blocks.
    submit_sit_rays(physics, scene);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut map: Option<Heightmap>,
    mut scene: Scene,
    rx: Receiver<Request>,
    inbound: Receiver<Inbound>,
    wake: Arc<AtomicBool>,
    ready: Sender<()>,
    frame_physics: FramePhysics,
    ossl: Arc<OsslGate>,
    throttles: EngineThrottles,
    bridge_tx: Sender<Request>,
) {
    let mut layers = map.as_ref().map(compress::land_layers).unwrap_or_default();
    // `TerrainModule.UpdateBakedMap` (`TerrainModule.cs` 752-758, Q624): when
    // `Scene.Bakedmap` is null the pin copies the loaded channel into
    // `m_baked`. The region installs the store's `bakedterrain` row through
    // `set_baked_terrain` when it has one; this copy is the no-row baseline
    // and covers the window before a row lands.
    if scene.baked.is_none() {
        scene.baked = map.as_ref().map(Heightmap::baked_copy);
    }
    // `Scene.Start()` (`Scene.cs` 1657) stamps `m_unixStartTime` before the
    // first frame runs, and `llGetEnv`'s `region_start_time` and
    // `region_up_time` read it (Q460). The top of the run loop is the same
    // instant: the scripts start below, and the clock the getters read is
    // the same one the difference comes from.
    scene.unix_start = scene.wall_now().secs;
    // The frame's own period, not `[Startup] FrameTime`. The region's ini
    // supplies `[Jolt]` and `[Startup] physics`. Drop detaches this thread;
    // the frame does not join it. Ordinary startup leaves `stock_heartbeat`
    // empty, so the drop box is not placed.
    let started = if let Some(heartbeat) = frame_physics.stock_heartbeat {
        Physics::for_stock_drop(heartbeat)
    } else {
        Physics::start(&frame_physics.config, FRAME_TIME)
    };
    let Ok(physics) = started else {
        return;
    };
    // Q153c: the region's extent, which `KeepInRegion` clamps an arrived pose to
    // and the stand-in's border fail reads. A terrain edit mutates the map this
    // loop borrows but never replaces it, so one read at the start is the whole
    // life of the fact — except for the Q734 admin heightmap install, which the
    // drain below applies and which re-reads the extent off the map it left.
    scene.character_extent = character::region_extent(map.as_ref());
    scene.camera_supported = physics.supports_camera_ray();
    // `[Jolt] PhysicsSit` (Q199a), read from the config the worker was started
    // with: `JoltScene.SitAvatar` gates its dispatch on it (2483-2484 at Pin10)
    // and answers 0 when it is off, which is the base `PhysicsScene.SitAvatar`'s
    // answer and the direct path's cue.
    scene.physics_sit_gate = physics.physics_sit();
    // `PhysicsScene.Initialise` (`PhysicsScene.cs` 118-122): the region's
    // field and water are on the physics scene before the first request, so
    // the scene never steps without them. A map the worker refuses — not the
    // 256 m cell count, or a non-finite cell — leaves the region without a
    // field and is logged, as the C# module logs the refused terrain body.
    if let Some(map) = map.as_ref()
        && let Err(error) = physics.set_scene_terrain(map.cells())
    {
        log::error!("ferroan-scene: the startup terrain did not reach the worker: {error}");
    }
    if let Err(error) = physics.set_scene_water(scene.water_height) {
        log::error!("ferroan-scene: the startup water did not reach the worker: {error}");
    }
    // `ApplyPhysics` for each restored group as it joins the scene, before
    // the first viewer can attach.
    sync_prim_bodies(&physics, &mut scene, true);
    // `[Startup] Normalized55FPS` defaults to true (`Scene.cs` 1148).
    let normalized = frame_physics
        .config
        .get("Startup", "Normalized55FPS")
        .is_none_or(|raw| !raw.trim().eq_ignore_ascii_case("false"));
    let factor = statistics_fps_factor(normalized, FRAME_TIME);
    *crate::sim_stats::lock(&scene.script_clock.stats) = StatsShared::new(factor, Instant::now());
    match ScriptThread::start() {
        Ok(thread) => {
            install_ossl_gate(&thread, ossl);
            install_engine_throttles(&thread, throttles);
            // The scene-call bridge (Q432c): the script thread answers every
            // inline scene call of a session with an owner through this, on
            // the frame's own request channel. Installed before the first
            // request, as the gate is: a thread without one refuses every
            // scene call with the entry's own text.
            let facts_tx = bridge_tx.clone();
            let bridge = FrameBridge {
                tx: bridge_tx,
                in_flight: AtomicBool::new(false),
            };
            if let Err(error) = thread.set_scene_bridge(Arc::new(bridge)) {
                log::error!(
                    "ferroan-scene: the scene-call bridge did not reach the script thread: {error}"
                );
            }
            // Q474's two `RunAsync` damage calls (P4.G8.11): the frame's
            // factory builds `llDamage`'s and `llSetHealth`'s bodies per
            // session over the same request channel, because each carries the
            // host the script runs on and the frame thread owns the scene state
            // (D39). Installed before the first request, as the two above are.
            // A thread that never gets one registers neither, and a script
            // calling one faults with the lane's own message.
            if let Err(error) = thread.set_damage_lane_factory(
                super::scene_damage_health::damage_lane_factory(facts_tx.clone()),
            ) {
                log::error!(
                    "ferroan-scene: the damage lane bodies did not reach the script thread: {error}"
                );
            }
            // Q451's three-argument transfer call (P4.G6.5): the frame's
            // factory builds `llTransferOwnership`'s lane body per session
            // over the same request channel, because it carries the host and
            // the item the script runs on and the frame thread owns the scene
            // state (D39). The pin's shim defers the three-argument form to
            // the service lane (`SyscallShim.cs` 7547-7552); the one-argument
            // form is no lane call and the scene-call bridge above answers
            // it. Installed before the first request, as the above are. A
            // thread that never gets one registers no body, and a script
            // calling it faults with the lane's own message.
            if let Err(error) = thread.set_transfer_lane_factory(
                super::scene_derez_transfer_ownership::transfer_lane_factory(facts_tx.clone()),
            ) {
                log::error!(
                    "ferroan-scene: the transfer-ownership lane body did not reach the script thread: {error}"
                );
            }
            // The `llRequestSimulatorData` service body (Q460): the first
            // production lane body, installed before the first request as
            // the gate and the bridge are. The body runs on a lane worker
            // and reads the region's live facts through the frame's own
            // request channel — the clone above — because the frame thread
            // owns the scene state (D39) and a worker must not hold it.
            let lane = crate::simulator_data::registration(facts_tx.clone());
            if let Err(error) = thread.lane_register("llRequestSimulatorData", lane) {
                log::error!(
                    "ferroan-scene: the simulator-data lane body did not reach the script thread: {error}"
                );
            }
            // The part-facts seat the email family's lane bodies ask through
            // (Q370), on the Q460 pattern and over the same clone of the
            // frame's own request channel: a `Defer` or `RunAsync` body runs on
            // a lane worker, which the scene-call bridge's one-call-in-flight
            // rule cannot carry, so the nine prim facts a send resolves cross
            // here as owned data instead (D39, and
            // `docs/decisions/D-Q370-service-lane-prim-facts-request.md`).
            // Installed before the first request as the gate, the bridge and
            // that body are: a start before it boxes the email bodies with no
            // ask, which answers the pin's `World == null` and still sleeps.
            let ask: Arc<dyn ferroan_scripting::PartFactsAsk> =
                Arc::new(FramePartFacts { tx: facts_tx });
            if let Err(error) = thread.set_part_facts_ask(ask) {
                log::error!(
                    "ferroan-scene: the part-facts seat did not reach the script thread: {error}"
                );
            }
            let thread = Arc::new(thread);
            // The run-time state the Time row's scene calls are answered
            // from (Q510): the shared clock and the per-session marks,
            // published by the thread at session admission and retired
            // where the session ends. The frame computes the answers while
            // the thread is blocked inside the call (D181).
            scene.script_runtime = Some(thread.shared_runtime());
            // The reporter's own timer (`SimStatsReporter.cs` 185–189).
            match Reporter::start(
                Arc::clone(&scene.script_clock.stats),
                Arc::clone(&thread),
                STATS_INTERVAL,
            ) {
                Ok(reporter) => scene.script_clock.reporter = Some(reporter),
                Err(error) => log::error!("ferroan-scene: sim stats reporter: {error}"),
            }
            scene.script_clock.thread = Some(thread);
        }
        Err(error) => log::error!("ferroan-scene: script thread: {error}"),
    }
    if ready.send(()).is_err() {
        return;
    }
    let mut frames = 0u64;
    let mut physics_pose = Pose {
        ready: false,
        last_count: 0,
        total_steps: 0,
        time_dilation_bits: 1.0f32.to_bits(),
        stock_box: None,
    };
    let mut next = Instant::now() + frame_wait();
    loop {
        drain_inbound(&inbound, &wake, &mut scene, map.as_mut(), &physics);
        hand_to_physics(&physics, &mut scene);
        // Q841: the scripts of whatever left the scene on this pass end here,
        // on the frame that carried it, before the tick and behind no wait.
        drain_script_ends(&mut scene);
        // Q451, straight behind it: a parked transfer whose TAKE delete could
        // not post its ends — the command queue was full — answers on the
        // frame the post is accepted, so the script cannot run the statement
        // after its own deletion. Empty in a region no script parked one.
        scene.publish_deferred_transfers();
        let now = Instant::now();
        let wait = next.saturating_duration_since(now);
        if wait.is_zero() {
            // Pose after the reply, then the stand-in. The reply carries the
            // stock drop box only when that scenario is running. An ordinary
            // region leaves it absent. P3.76 is what removes the stand-in. A refused
            // heartbeat is logged and leaves the queued ray and body in place.
            // The time is not dropped without a trace. Physics off skips the
            // worker and keeps the last dilation word. Objects and presences
            // still run. The next successful heartbeat answers the queued ray
            // and inserts the queued body before the step.
            //
            // A region whose pose owner is the characters (Q153c) carries its
            // character work on this same post and has its avatars' poses
            // written from the drain before the tick runs, so the stand-in leg
            // below skips them. Physics off leaves them holding their last pose:
            // no state arrives, and falling back to the stand-in there would be
            // two writers on one presence.
            if scene.physics_enabled {
                match take_physics_heartbeat(&physics, &mut scene, map.as_ref()) {
                    Ok(pose) => {
                        scene
                            .time_dilation
                            .store(pose.time_dilation_bits, Ordering::Release);
                        physics_pose = pose;
                    }
                    Err(error) => log::error!("ferroan-scene: physics heartbeat: {error}"),
                }
            }
            // `DrainCameraRays` answers before the step, inside `Simulate`.
            // Physics off answers nothing queued, but a worker that has gone
            // is still a miss here, so no reply waits on a paused region.
            deliver_camera_replies(&mut scene);
            frames = tick(&mut scene, map.as_mut(), frames);
            // The `llGetEnv` handler's mirror of the counter (Q460): the
            // handler runs inside `answer`, which the request arms read the
            // counter through, and the loop's own copy stays for
            // `Request::Frames`.
            scene.frame_count = frames;
            note_script_frame(&mut scene);
            pump_remote_data(&mut scene);
            pump_http_response(&mut scene);
            // `Scene.cs` 1964 and 1971–1972: the tail of one frame clears
            // `m_firstHeartbeat` and writes `m_lastFrameTick`, the two stamps
            // `Scene.GetHealth` reads at 6064 and 6072. Written before the wait
            // below, as the pin writes it before its sleep at 1984, so the age a
            // query reads includes the frame's own pacing. Q805.
            scene
                .health
                .note_frame(crate::frame_health::FrameHealth::now());
            next = next_tick(next, now);
            continue;
        }
        let request = match rx.recv_timeout(wait) {
            Ok(request) => request,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // A call sees every post its caller made before it.
        drain_inbound(&inbound, &wake, &mut scene, map.as_mut(), &physics);
        hand_to_physics(&physics, &mut scene);
        // Q841, as above: a delete, a take, a return, a crossing or an
        // attachment detach answered on this request ends its scripts on this
        // iteration, and the request below is answered after them.
        drain_script_ends(&mut scene);
        // Q451, as above: the retry for a transfer the drain above could not
        // finish, ahead of the requests this iteration answers.
        scene.publish_deferred_transfers();
        // A sample goes to the worker even when the heartbeat is skipped.
        #[cfg(test)]
        let request = match request {
            Request::SamplePhysics { reply } => {
                let _ = reply.send(physics.sample());
                continue;
            }
            Request::SceneWaterHeight { reply } => {
                let _ = reply.send(physics.scene_water_height());
                continue;
            }
            Request::SceneTerrainHeight { x, y, reply } => {
                let _ = reply.send(physics.scene_terrain_height_at(x, y));
                continue;
            }
            Request::GetInertiaData { local_id, reply } => {
                let _ = reply.send(scene.inertia_answer(&physics, local_id));
                continue;
            }
            Request::InertiaState { root, reply } => {
                let _ = reply.send(inertia_observation_for_test(&scene, root));
                continue;
            }
            Request::TaintTerrain { x, y, value, reply } => {
                if let Some(map) = map.as_mut() {
                    map.assign_cell(x, y, value);
                }
                let _ = reply.send(());
                continue;
            }
            other => other,
        };
        if !answer(
            request,
            &mut scene,
            map.as_ref(),
            &layers,
            frames,
            physics_pose,
            Some(&physics),
        ) {
            break;
        }
        // Q458: the `llModifyLand` brushes the answered call posted to the
        // scene, applied here with the map this loop owns and before the
        // loop answers anything else — the script's later call sees the
        // brush the pin's synchronous `client_OnModifyTerrain` lets it see
        // (frame/scene_ground_textures_modify_land.rs).
        scene.drain_script_brushes(map.as_mut());
        // The heightmap mutation the answered scene call queued (Q519):
        // `osSetTerrainHeight`'s cell write or `osTerrainFlush`'s taint. The
        // reply already reached the script thread inside `answer`, and this
        // drain runs before the next request is received, so a script's next
        // call reads what this one wrote — the pin's synchronous write and
        // this one-iteration-later write answer every script observation
        // alike (D39: the frame owns the scene state).
        if let Some(mutation) = scene.pending_height_mutation.take()
            && let Some(map) = map.as_mut()
        {
            mutation.apply(map);
        }
        // The admin heightmap install the gated request queued (Q734):
        // `XmlRpcLoadHeightmapMethod`'s replace or merge, standing in for
        // `TerrainModule.LoadFromFile`'s channel assignment (355-400) and
        // `LoadFromStream`'s merge (440-478). The drain runs after the height
        // mutation above, so a load that follows a queued cell write lands on
        // the map the cell write left, and after `answer` because `answer`
        // holds this loop's map immutably (D39). The layers, the region's
        // extent and the baked copy re-read off what the install left
        // (`UpdateBakedMap`, 752-758); no physics field is resubmitted — the
        // pin's `UpdateBakedMap` touches no physics, and this frame's startup
        // terrain submission is one-time (Q217).
        if let Some(install) = scene.pending_terrain_install.take() {
            super::scene_admin_heightmap::apply_install(&mut map, &mut layers, &mut scene, install);
        }
        // An edit, rez or delete the request made reaches the worker now.
        hand_to_physics(&physics, &mut scene);
        // A local teleport stands a sitter up (`StandUp`), which sends.
        scene.send_animation_packs();
    }
    // Q802's stop save, before the reaping below: the request channel is
    // dropped first, so the requests a script's parked scene call queued lose
    // their receiver and the call answers its failure — the command loop
    // frees for the save even with a script still inside a call. The hook
    // then waits its bound for the answer and gives the wait up at the bound,
    // reporting on `script.save-bound`; the store travels with the command as
    // its writer, so a save the loop answers late is still written
    // (`frame/script_save.rs` names the window). The wait is bounded so the
    // reaping below runs whatever the script thread is doing: a script inside
    // an execute call that never returns would hold this worker, and this
    // worker is the thread `Drop` joins.
    drop(rx);
    script_save::save_at_stop(&scene.script_clock);
    // Q571d's reaping, on both exits: a row write still pending when the
    // region stops is dropped and reported, never kept. The pin's own
    // equivalent is `Close` (AvatarFactoryModule.cs 159–161), which is empty
    // and loses every pending entry silently; the row requires the report
    // and decides it as a logged loss with no limit id
    // (docs/found/Q571d.md).
    scene.report_pending_saves();
}

/// The fan-out's bound check, as the thread's own `(configured, observed)`
/// pair, or `None` when both ride through. The thread's `post_http_response`
/// checks the same two bounds per post (`thread.rs` 8073-8098) and keeps them
/// as the backstop for a post that reaches it another way; the fan-out checks
/// them once for the prim before it copies the post per script, so one
/// over-bound answer reports once and not once per script. The request id is
/// read first, in the thread's own order, so a post over both reports the id's
/// pair. The test is `frame/tests/http_post_bound.rs`.
pub(super) fn over_post_bound(post: &HttpResponsePost) -> Option<(u64, u64)> {
    let id = post.request_id.len() as u64;
    if id > POST_KEY_BYTES as u64 {
        return Some((POST_KEY_BYTES as u64, id));
    }
    let body = post.body.len() as u64;
    if body > POST_HTTP_BODY_BYTES as u64 {
        return Some((POST_HTTP_BODY_BYTES as u64, body));
    }
    None
}

/// The frame's half of the pin's pump (`AsyncCommand/Plugins/HttpRequest.cs`
/// 58-115): drain the door's completed queue and fan each response out to
/// the prim the request was made from, the way `PostObjectEvent` does
/// (`PhloxEngine.cs` 1968-2050) — every LSL item of that part's inventory
/// (`DrainPrimLane` 2022-2050 posts to `TaskInventory`'s `LSLText` entries),
/// the post not waiting. A gone part posts nothing, as `PostObjectEvent`
/// answers false for a null part (1970-1971), and a response whose script
/// was reset or removed never reaches the drain: the door's ownership check
/// (`HttpRequest.cs` 149-224) dropped it there. An empty prim posts nothing
/// and reports nothing either, as the notecard fan-out does.
///
/// Two divergences the pin does not have: the fan-out order, which
/// `docs/found/Q372.md` records as its divergence (10) — the pin clones the
/// task inventory and enumerates it with no sort (`PhloxEngine.cs`
/// 2036-2042 at Pin10), Ferroan in the stored inventory's order — and the
/// caps, which the pin has none of here, its module having already cut the
/// response at `read_body` (`HttpRequestModule.cs` 386-393). Ferroan refuses
/// an over-bound one once for the prim, as the notecard fan-out refuses an
/// over-bound card (`script.dataserver-post-bytes`' row in `docs/LIMITS.md`),
/// and divergence (5) records where that refusal lands.
pub(super) fn pump_http_response(scene: &mut Scene) {
    let Some(door) = scene.http_request.as_ref() else {
        // The pin's pump returns on the null module: the plugin's
        // `CheckHttpRequests` takes the module through the world, and a world
        // with no registered module answers null (`HttpRequest.cs` 58-64).
        return;
    };
    let Some(thread) = scene.script_clock.thread.as_ref() else {
        return;
    };
    for (local, post) in door.drain() {
        let Some(part) = scene.objects.script_part(local) else {
            // The pin's null part: `PostObjectEvent` answers false and the
            // pump ignores it (1970-1971, 102-103).
            continue;
        };
        let items: Vec<_> = part
            .items
            .iter()
            .filter(|item| item.asset_type == ASSET_TYPE_LSL_TEXT)
            .collect();
        if items.is_empty() {
            continue;
        }
        if let Some((configured, observed)) = over_post_bound(&post) {
            // Once for the prim, before the fan-out copies the post per
            // script, so one over-bound answer raises one readout and not one
            // per script — the notecard fan-out's shape, which
            // `script.dataserver-post-bytes`' row in `docs/LIMITS.md` states.
            refuse(
                SCRIPT_HTTP_RESPONSE_POST,
                Kind::Hard,
                configured,
                observed,
                "http-response-post",
            );
            log::warn!(
                "ferroan-scene: an http_response over the post cap was refused before the fan-out; no script of the prim hears it"
            );
            continue;
        }
        for item in items {
            if let Err(error) = thread.post_http_response(item.item_id, post.clone()) {
                log::warn!(
                    "ferroan-scene: an http_response event did not reach the script thread: {error}"
                );
            }
        }
    }
}

/// One frame: step every avatar, run `ScenePresence.Update` on each, count
/// the frame, and send the minimap dots on every 50th. Returns the count.
pub(super) fn tick(scene: &mut Scene, map: Option<&mut Heightmap>, frames: u64) -> u64 {
    scene.schedule_rez_follow_ups(false);
    // Q153c: the stand-in steps every presence the character leg does not own.
    // The pose owner is the first half of that and a seat the second, so the two
    // writers cannot meet on one presence however the owner was resolved — and a
    // characters region owns its avatars from the arrival, before any seat
    // exists (Q910 FIX 3).
    step_avatars(
        scene.pose_owner,
        &mut scene.presences,
        map.as_deref(),
        &scene.characters,
    );
    consider_children(scene, scene_now_ms());
    // The delayed stop's `AddNewMovement` can change the movement state.
    scene.send_animation_packs();
    // Q653: the ban and access legs of `CheckForSignificantMovement`
    // (`ScenePresence.cs` 4736-4756), run before the parcel stamp below so
    // the entry leg reads the stamp the pin's handler reads before it writes
    // it (`LandManagementModule.cs` 459-464).
    scene.ban_enforcement_movement(map.as_deref());
    // Q721's review FIX 5: re-offer the `experience_permissions_denied` posts the
    // script thread's shared command queue refused while it was full, before the
    // parcel pass can add another. The pin has no counterpart - its `PostEvent`
    // (`PhloxExecutionScheduler.cs` 757 at Pin10) enqueues on an unbounded queue
    // and cannot refuse - so the list is Ferroan's own bounded state and the tick
    // is where it drains.
    scene.experience_denials_due();
    // `EventManagerOnClientMovement` after the avatar has moved. A teleport
    // only stores the new position; this is the send on the next tick.
    note_parcel_crossings(scene);
    update_presences(scene);
    heartbeat_end(scene);
    // `OnRegionHeartbeatEnd` (XferModule.cs 79, Q735): the Xfer machine's
    // resend and expiry sweep, gated at 750 ms inside the module (119). The
    // pin hands the work to the .NET thread pool (128-138); the frame thread
    // runs it, as the module's note records.
    xfer_tick(scene);
    scene.send_animation_packs();
    // `HandleAppearanceUpdateTimer`: a due `AgentSetAppearance` broadcast and
    // row write. C#'s timer is a separate 500 ms loop; the frame's tick stands
    // in for it, so each fires at the first tick past its deadline.
    scene.appearance_due(Instant::now());
    // `OnEndParcelFrozen` (Q658a): the parcel freeze's end, drained here
    // because C#'s `System.Threading.Timer` (`LandManagementModule.cs` 2573)
    // is a separate loop the frame cannot ride, and because a deadline that
    // rides the presence leaves with it when the avatar logs out. The same
    // stand-in as the two above: each fires at the first tick past its
    // deadline, and the sitting and crossing drops run on the same pass.
    scene.freeze_due(Instant::now());
    // `BotManager`'s nav poll (Q634): the same 500 ms stand-in for the pin's
    // timer (BotManager.cs 161-162, 190-193), reading the poses `step_avatars`
    // integrated above and advancing waypoints, waits and follows.
    scene.nav_poll_due(Instant::now(), map.as_deref());
    // `ExpiringCacheOS`'s 10 s purge timer (`ExpiringCacheOS.cs` 65-68,
    // 101-144), for the `ParcelInfoRequest` reply cache (Q701b): the same
    // stand-in, each purge running at the first tick past its deadline.
    scene.parcel_info.purge(Instant::now());
    // `execExpDeltaRequests`'s 500 ms `TryTake` timeout
    // (`EstateManagementModule.cs` 1329 at Pin10, 1334-1356 for the flush it
    // reaches): the pin's worker is a thread-pool task of its own and this frame
    // is the task, so the same stand-in as the three above, and the estate
    // Experience batch's stores and replies run at the first tick past the
    // deadline the last recorded request set (Q720).
    scene.experience_flush_due(Instant::now());
    // `Scene.Update` counts the frame first, then tests it.
    let frames = frames.saturating_add(1);
    // `Scene.MainTask`'s terrain wiring (`Scene.cs` 1769-1777 at Pin10,
    // 1768-1776 at the Pin8 this row cites; the same loop in both): the
    // check runs on `Frame % 4 == 0`, the tick on
    // `Frame % m_update_terrain == 0`, the check first when a frame is due
    // for both. A region without a heightmap has no terrain to check or
    // store, as the pin's module never runs without its channel.
    if let Some(map) = map {
        if frames.is_multiple_of(TERRAIN_CHECK_EVERY_FRAMES) {
            scene.terrain_check(map);
        }
        if frames.is_multiple_of(scene.update_terrain_every_n_frames) {
            scene.terrain_tick(map);
        }
    }
    if frames.is_multiple_of(COARSE_EVERY_FRAMES) {
        scene.send_coarse_locations();
    }
    // Q466's target walk: `Scene.Update` calls `CheckAtTargets` at 1832 every
    // frame, and it is the one driver of that loop not behind a `Frame % n`
    // test, so the tick runs it every frame too and the frame's clock stands in
    // for the pin's (D6). The pose steps above have run, so the walk reads the
    // poses this frame produced and not the last one's. A replay holds it off
    // and raises it by hand (`Scene::check_targets`'s own gate).
    scene.check_targets();
    // The frame's OnFrame (`Scene.cs` 1871–1878), which `WindModule.WindUpdate`
    // subscribes to: the rate gate, the prune, the generation and the packet
    // every open viewer gets.
    scene.send_wind();
    // Q569e: the frame's second `OnFrame` subscriber, `EnvironmentModule.
    // UpdateEnvTime` (`EnvironmentModule.cs` 931-939, attached at 208), which
    // the 2.5 s gate lets through and which walks the viewers when it does.
    // Its own gate is the whole cost on the frames it refuses — the empty-region
    // return comes first, so a region with no viewer takes no guard and parses no
    // cell at all. The wind packet and this one are independent: neither reads
    // what the other wrote, and the pin's two subscribers are registered by two
    // modules whose relative order no viewer can observe.
    scene.update_env_time();
    scene.note_occupancy();
    // Q219b: one frame's share of an OAR object load the region admitted. The
    // pin has no counterpart here — `DearchiveRegion` runs its clear and its
    // `LoadObjects` inside one call on the console thread — so the position is
    // Ferroan's: after the tick's viewer-facing legs, which read the scene as it
    // was at the start of the frame, and before the backup, so a load that
    // finished inside this tick has its dirty marks collected by the next one
    // rather than waiting a frame longer than it has to.
    scene.oar_objects_tick();
    // Q221: one frame's share of an OAR load's parcel stores. The pin's adds and
    // their stores are one run on the console thread; Ferroan's parcel bound and
    // its four-deep backup channel are not, so the rest of a large load's stores
    // wait on `Scene::oar_parcels` and go out here a bounded number at a time.
    // Before the backup and the flush for the same reason Q219b's is: a load
    // that finished inside this tick reaches the database in this tick.
    scene.oar_parcels_tick();
    // Q849: `Scene.Update`'s temporary-object sweep (`Scene.cs` 1856-1865 at
    // Pin10), on `Frame % m_update_temp_cleaning == 0` and ahead of the backup
    // block, which is where the pin puts it: after the presence legs, so a stand
    // the sweep caused this frame has already happened, and before
    // `Backup(false)`, so the group's row delete is queued and flushed by the
    // sweep itself and the batch behind `maybe_backup` never prepares it. The
    // candidate list is the deadline table's roots and not the region's objects,
    // so a region with no temporary object takes one map read on the frames the
    // gate lets through and nothing at all on the rest.
    if frames.is_multiple_of(scene.update_temp_cleaning_every_n_frames) {
        scene.clean_temp_objects();
    }
    if !scene.backup_stopped {
        scene.maybe_backup(frames);
    }
    // Q648: a land write the channel refused while full rides the next
    // heartbeat; the `None` check is the whole cost when it was sent.
    scene.flush_pending_land();
    frames
}

/// `PhloxEngine.cs` 1877: the bounded wait after `on_damage` is skipped when the
/// thread that raised the damage IS the script thread, because a handler posted to
/// that thread could never run while the door waits for it. `script` is the script
/// thread's id when one is installed and `None` otherwise, in which case there is
/// no delivery that could post a handler either, so the door waits.
///
/// The comparison takes the caller's id rather than reading the current thread:
/// the frame thread answers the request, and reading `std::thread::current()`
/// there could never answer the question.
pub(super) fn may_wait_for(caller: ThreadId, script: Option<ThreadId>) -> bool {
    script.is_none_or(|thread| caller != thread)
}
