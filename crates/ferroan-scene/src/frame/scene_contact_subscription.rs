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
//     (the three subscription masks 101-110, UpdatePhysicsSubscribedEvents
//      5415-5449 of which this file carries the CombinedEvents merge
//      5425-5429, the three-way cut 5432-5437 and the subscribe test
//      5439's second disjunct, and the refresh its six call sites ask for
//      1967, 2361, 4939, 5016, 5499 and SceneObjectGroup.cs 3118-3125)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Which prims the worker tells about a contact at all (Q932, P4.20d3d): the
//! mask half of `UpdatePhysicsSubscribedEvents`' subscribe test, and the refresh
//! that keeps it true while the region runs.
//!
//! The pin subscribes a part when `hassound || CombinedEvents != 0`
//! (`SceneObjectPart.cs` 5439). [`crate::stored_scene`] carries the first
//! disjunct and only the first — `ScenePrim::wants_contact_events` is its
//! `hassound`, which needs the physics flag — because the second needs the
//! group's aggregated script-event mask and the region frame is the only thread
//! that can read one: the words live in the script thread's own run-time marks
//! and are published there (D181), so the store, which cooks the descriptor,
//! cannot see them. This file is the other half. [`Scene::apply_contact_subscription`]
//! ORs the mask half into the descriptor the store built, and
//! [`refresh_contact_subscriptions`] marks every placed root for a re-derivation
//! on the pass a running script's word moved.
//!
//! The two halves meet in one place, `frame/run.rs`'s `sync_prim_bodies`, and
//! nowhere else: that function is the only writer of `Scene::physics_placed`,
//! the record the worker's prims are diffed against, so a descriptor that has
//! been through here and one that has not can never be compared. The diff's own
//! answer to this is a gate it lifts out of the four in-place comparisons
//! (`material_only`, `shape_only` and `buoyancy_only` no longer see it, and
//! there is no `subscription_only` beside them — Q932 review FIX 1 removed it,
//! because a test that answers only one kind of difference lets a pass carrying
//! a `llSetBuoyancy` **and** a script's word take the recreate), and it pushes
//! the gate to the worker in place through
//! [`ferroan_physics::Physics::set_scene_prim_contact_events`] rather than
//! removing and placing the body. That matters: the fall-through's remove and
//! place gives a body the stored pose, and a part whose script changed state
//! mid-fall would be put back where it started. The pin does not recreate
//! either — `JoltPrim.SubscribeEvents` (`JoltPrim.cs` 2286-2296 at Pin9
//! `41f18f983b`) flips the live body's record and leaves the body alone.
//!
//! What the mask decides is **who is told**, and nothing about what is said.
//! The raise a told part makes is [`Scene::raise_object_events`]'s, and the
//! gate over it is the route's own scan of the held sessions
//! ([`Scene::send_collision_event`]), so a part subscribed here by a handler
//! Ferroan does not raise — the three land bits, which are a later row — is
//! told and then gated, which costs a dispatch and notifies nobody. The three
//! masks are ported whole for that reason: 5432-5437 cuts on all six bits and
//! cutting on four would subscribe a different set of parts from the pin's.
//!
//! The refresh is a **change signal and not a payload**.
//! [`ferroan_scripting::SharedRuntime::take_subscription_change`] names no
//! session, so this cannot ask which prim moved and marks every root the region
//! has placed. The cost of that is the re-derivation and not a body: the
//! descriptor build cooks nothing, the mask read is a hash lookup per part and
//! an unlocked read of the marks for the parts that hold a script, and
//! `sync_prim_bodies`'s diff answers which gates actually moved. The bound is
//! the placed set, which `physics.scene-bodies` caps, and it runs on a pass a
//! word moved and on no other.
//!
//! A third mark joins those two when the worker refuses, and since the eighth
//! round it is the whole of a retry's drive. `frame/run.rs`'s
//! `schedule_uncertain_roots` reads `Scene::physics_gate_uncertain` — the locals
//! a refused read, a refused probe, a refused placement or a refused chunk left
//! unconfirmed — and marks the root each of them answers to **now**, each root
//! once and nothing else. No path stores a root when the refusal happens, so a
//! child detached in between, linked into another object, or made a root of its
//! own is found by its own current root and not by the one it was left under; a
//! local whose part has left the scene leaves the set there, and otherwise a
//! local leaves it only on an answer of the worker. The bound is the set's own
//! and not a new one: at most one mark per distinct root owning an uncertain
//! local, nothing dropped to fit, so what does not fit stays in the set for the
//! next handoff, and an object with nothing uncertain in it is not marked at all.

use super::*;

/// One engine event's bit of a subscription word, spelled the way
/// [`ferroan_scripting::SharedRuntime::ANYTOUCH`] spells the touch trio: the
/// `LSLBuiltins.h` event index less one. The pin's own bits are the C#
/// `scriptEvents` enum's (`SceneObjectGroup.cs` 101-158 at Pin10) and are a
/// different numbering of the same nine events; Ferroan's words are the
/// engine's, so the masks below are built from the indices and not copied.
const fn event_bit(event: ObjectEvent) -> u64 {
    1u64 << (event.index() as u64 - 1)
}

/// `PhysicsNeededSubsEvents` (`SceneObjectPart.cs` 101-104 at Pin10): the six
/// bits a part that is neither a volume detector nor phantom is cut to at
/// 5437 — `collision`, `collision_start`, `collision_end`, `land_collision`,
/// `land_collision_start`, `land_collision_end`.
pub(super) const PHYSICS_NEEDED_SUBS_EVENTS: u64 = event_bit(ObjectEvent::Collision)
    | event_bit(ObjectEvent::CollisionStart)
    | event_bit(ObjectEvent::CollisionEnd)
    | event_bit(ObjectEvent::LandCollision)
    | event_bit(ObjectEvent::LandCollisionStart)
    | event_bit(ObjectEvent::LandCollisionEnd);

/// `PhyscicsPhantonSubsEvents` (`SceneObjectPart.cs` 105-107 at Pin10), the
/// three land bits a phantom part is cut to at 5435. The spelling of the C#
/// constant's name is the pin's, typo included, so a reader grepping the two
/// trees finds the same word.
pub(super) const PHYSICS_PHANTOM_SUBS_EVENTS: u64 = event_bit(ObjectEvent::LandCollision)
    | event_bit(ObjectEvent::LandCollisionStart)
    | event_bit(ObjectEvent::LandCollisionEnd);

/// `PhyscicsVolumeDtcSubsEvents` (`SceneObjectPart.cs` 108-110 at Pin10): the
/// two object bits a volume detector is cut to at 5433. A detector raises
/// start and end and not `collision`, which is 3108's gate over the raise
/// ([`crate::frame::scene_collision_raise`]) and the reason the two object bits
/// and not the three.
pub(super) const PHYSICS_VOLUME_DTC_SUBS_EVENTS: u64 =
    event_bit(ObjectEvent::CollisionStart) | event_bit(ObjectEvent::CollisionEnd);

impl Scene {
    /// The pin's `AggregatedScriptEvents` for one part (`SceneObjectPart.cs`
    /// 5451-5465 at Pin10): the OR of the subscription words of the LSL items
    /// the part holds, which is what [`ferroan_scripting::SharedRuntime::subscription_mask`]
    /// already answers for a list of items (Q859) and what the grab path reads
    /// through [`Scene::holds_anytouch`] for the same reason — the frame cannot
    /// ask the blocked script thread, so it reads what the thread published.
    ///
    /// Zero for a part with no runtime, no item list or no held session, which
    /// is the pin's `AggregatedScriptEvents` after `RemoveScriptEvents` (3212)
    /// and after a stop, both of which leave the same nothing behind. An empty
    /// item list answers zero without taking the marks' lock: most parts of a
    /// region hold no script and the refresh walk reads every one of them.
    pub(super) fn aggregated_script_events(&self, local_id: u32) -> u64 {
        let Some(runtime) = self.script_runtime.as_ref() else {
            return 0;
        };
        let Some(items) = self.objects.script_item_ids(local_id) else {
            return 0;
        };
        if items.is_empty() {
            return 0;
        }
        runtime.subscription_mask(&items)
    }

    /// The mask half of 5439 over one root's descriptors, ORed into each one's
    /// `wants_contact_events`, which the store built carrying the `hassound`
    /// half alone.
    ///
    /// 5425-5429 merges the part's own word with its root's, and 5432-5437 cuts
    /// the merge by the part's kind. The kind is read off the descriptor and
    /// not off the store: `sensor` is the pin's `VolumeDetectActive` as
    /// Ferroan spells it and `phantom` is the group's PHANTOM bit.
    ///
    /// The two spellings of the first are not the same test, and the difference
    /// is worth stating because the two modules that read it do not read it the
    /// same way. The pin's getter (310-318) reads the JointLP2P bit and
    /// nothing else — `primFlagVolumeDetect` is that bit, and the comment above
    /// it records the C# calling it the wrong flag. Ferroan's `sensor` is
    /// `prim_flags::volume_on`, which ORs in the part's `volume_detect` field
    /// as well, and the two cannot disagree on a part the region holds: every
    /// writer keeps them in step on the same 0x4000 — `set_volume_detect`
    /// (574-580) writes both, each of the three SQL row readers writes both
    /// too (SQLite's `objects.rs` 1171-1175 and 1268, MySQL's 2081 and 2201,
    /// PostgreSQL's 2868 and 2962), and both OAR arms do the same
    /// (`xml_read.rs` 403-407 and 429-436). It is also the same test
    /// `hassound`'s first conjunct takes, so the descriptor and the store
    /// agree on which half of 5439 a part earns.
    ///
    /// The pin reads its phantom test off the part's own `m_flags`, and on a
    /// part of a physical linkset that is the root's effective flag, because
    /// `ApplyPhysicsToParts` hands every part `m_rootPart.GetEffectiveObjectFlags()`
    /// (`SceneObjectGroup.cs` 3163-3178 at Pin10) — so the root's bit is the
    /// pin's runtime figure and not a shortcut.
    ///
    /// One call carries one root's parts, so the root's word is read once and
    /// every member merges with it. `physics_prims` builds a group's descriptors
    /// against one root and gives every one of them that root's `link_root`, so
    /// the first part's is the group's.
    pub(super) fn apply_contact_subscription(&self, prims: &mut [ferroan_physics::ScenePrim]) {
        let Some(first) = prims.first() else {
            return;
        };
        let root_events = self.aggregated_script_events(first.link_root);
        for prim in prims.iter_mut() {
            let part_events = self.aggregated_script_events(prim.local);
            let combined = part_events | root_events;
            let cut = if prim.sensor {
                PHYSICS_VOLUME_DTC_SUBS_EVENTS
            } else if prim.phantom {
                PHYSICS_PHANTOM_SUBS_EVENTS
            } else {
                PHYSICS_NEEDED_SUBS_EVENTS
            };
            prim.wants_contact_events |= combined & cut != 0;
        }
    }
}

/// Marks every root the region has placed for `sync_prim_bodies`'s next pass,
/// on the pass a running script's subscription word moved (Q932).
///
/// The pin re-derives a part's subscription from six call sites: the physics
/// shape type (1967), `ApplyPhysics` (2361), both arms of `UpdatePrimFlags`
/// (4939, 5016), `aggregateScriptEvents`' non-root branch (5499) and, for the
/// root's own change, the group's walk over **every** part
/// (`SceneObjectGroup.cs` 3118-3125). Ferroan's last three are the store's and
/// need nothing here: every flag that feeds the subscription — PHYSICS,
/// PHANTOM, JointLP2P — also feeds another field of the descriptor, so an edit
/// raises its own mark and `sync_prim_bodies` re-derives the whole group, and a
/// link change re-places the compound. What is left is the one the store cannot
/// see, a script's own word moving, and the pin's answer to it is the group's
/// walk: every part re-derives. This is that walk, over the roots the worker
/// holds rather than over every part in the region.
///
/// The mark carries the `Flags` reason, the arm that passes no `applyDynamics`:
/// nothing here places or removes an actor, so no root's force pair is
/// re-pushed, and a root that was already marked for a route that does keep its
/// `ApplyPhysics` reason, which is the reason the store's own mark function
/// never overwrites.
///
/// Takes the flag whether or not anything is placed. A region with no bodies has
/// nothing to re-derive, and a body placed on a later pass is placed with the
/// words as they stand then.
pub(super) fn refresh_contact_subscriptions(scene: &mut Scene) {
    let Some(runtime) = scene.script_runtime.as_ref() else {
        return;
    };
    if !runtime.take_subscription_change() {
        return;
    }
    let roots: Vec<u32> = scene.physics_placed.keys().copied().collect();
    if roots.is_empty() {
        return;
    }
    scene.objects.mark_subscription_refresh(&roots);
}
