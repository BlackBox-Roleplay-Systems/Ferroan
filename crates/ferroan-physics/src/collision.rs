// Copyright (c) Contributors, http://opensimulator.org/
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
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
// THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The sound gate is ported from SceneObjectPart.cs. Cite that file's lines
// 1-26. The play check is CollisionSounds.cs. The text is
// licenses/OpenSimulator-BSD-3-Clause.txt.

// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt/CollisionFrameTracker.cs
//   (lines 45-212)
//   and
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   (DispatchContacts, lines 3253-3416; the avatar block, 3351-3362;
//   AvatarFeetNormalZ, 3424; _frameIds and _framePrims, 3260-3283;
//   _frameAvatars, 3285-3293; StillTouchingAsleep,
//   lines 3538-3550; and GetTopColliders, 3705-3718)
//   and
//   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.cs
//   (the avatar contact reports, PushCharacterBodyContact 3195-3216 and
//   PushCharacterCharacterContact 3718-3739)
//   and
//   Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsActor.cs
//   (ContactPoint, lines 73-98, and CollisionEventUpdate.AddCollider,
//   lines 137-155)
//   and
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   (PhysicsCollisionUpdate's collision plane, lines 5708-5733, and the
//   protected-avatar branch before the damage walk, 5738-5739)
//   and
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   (lines 3036-3062)
//   and
//   Source/OpenSim.Region.Framework/Scenes/CollisionSounds.cs
//   (lines 170-179 and 219-228)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The actor set remains available under MPL-2.0. The sound gate remains
// available under BSD-3-Clause. Both form part of Ferroan's MIT-licensed
// work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0 AND BSD-3-Clause

//! One frame of actor-set collision dispatch.
//!
//! `DispatchContacts` turns contact reports into one set per subscribed prim.
//! A duplicate pair in the same heartbeat collapses when substeps are merged.
//! A pair that is asleep on both sides stays. Ground alone is sent again.
//! Overflow ends nobody. Current nonempty sets go out before those ends, so a
//! lower id that ends stays after a higher id that acquires a contact.
//! Actors or contacts past the contact-buffer cap are dropped, that frame is
//! treated as overflow, and actor ids kept across overflow stay inside the cap.
//! Repeat timestamps are kept only for those retained ids.
//! A sound is `abs(speed) > 0.2` on a new contact, for either sign, and the
//! play path also requires `abs(speed) >= 0.2f`.
//!
//! Q144 (`JoltScene.cs` 3325-3362): delivery goes to the *struck* part on each
//! side, the report's child user data, and names the other side by its body,
//! the root of a physical linkset. A volume-detect actor's contacts reach it
//! alone, so the part it passes through is not told.
//!
//! Q152 (`JoltScene.cs` 3351-3362 and 3424): an avatar's own contact is
//! reported with the avatar as side A and **no body**, so an id that resolves
//! through `_frameAvatars` is told too, and land is named 0 and an object by
//! its root. Two avatars meeting are told each other, the second with the
//! reversed normal, because Jolt reports the contact in only one character's
//! update. A contact is at the feet when its normal points down by more than
//! [`AVATAR_FEET_NORMAL_Z`], strictly, and that flag is what
//! [`collision_plane`] selects on. An avatar's update goes every heartbeat:
//! the delivery gate is `ActorSets::should_deliver`, not the part's repeat
//! window.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use ferroan_diag::{Kind, PHYSICS_CONTACTS, drop_bound};

/// `CollisionFrameTracker.MinRepeatSeconds`.
pub const MIN_REPEAT_SECONDS: f64 = 0.13;

/// The double subtracted inside `ShouldDeliverToPart` (`1e-9`).
pub const MIN_REPEAT_EPSILON: f64 = 1e-9;

/// `JoltScene.AvatarFeetNormalZ` (`JoltScene.cs` 3424). A contact whose normal
/// points from the avatar into the surface is under the feet when that normal's
/// Z is **strictly** below minus this, so a surface tilted less than 60 degrees
/// from level counts and a wall or ceiling does not. The test at 3353 is
/// `c.Normal.Z < -AvatarFeetNormalZ` and at 3361 `-c.Normal.Z <
/// -AvatarFeetNormalZ`: exactly `-0.5` is not the feet on either side.
pub const AVATAR_FEET_NORMAL_Z: f32 = 0.5;

/// `ScenePresence.CollisionPlane`'s field initialiser (`ScenePresence.cs` 311)
/// and both of `PhysicsCollisionUpdate`'s fallbacks (5709, 5732): the unit W
/// plane, what an avatar carries while nothing has set it.
pub const UNIT_W: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// `JoltScene.GetTopColliders`'s cap: the literal 25 at `JoltScene.cs` 3705 in
/// its comment and at 3716 in the call, the number `TopColliders` drops past.
pub const TOP_COLLIDER_CAP: usize = 25;

/// A contact the dispatcher kept.
///
/// Penetration is always 0, which is the constructor `DispatchContacts` uses on
/// both paths. `feet` is `ContactPoint.CharacterFeet` (`PhysicsActor.cs` 79):
/// true on a prim's contact, because that path takes the three-argument
/// constructor which sets it (`PhysicsActor.cs` 87), and on an avatar's the
/// report's own strict test (`JoltScene.cs` 3353, 3361).
#[derive(Clone, Copy)]
pub struct KeptContact {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub relative_speed: f32,
    pub feet: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactPhase {
    Begin,
    Persist,
    End,
}

/// One report in the heartbeat buffer. Child ids are the struck parts. User
/// ids are the bodies, which name the other side.
///
/// `body_a` and `body_b` are `ContactReport.BodyA.IsValid` and
/// `BodyB.IsValid` (`IPhysicsBackend.cs` 53, `Value != 0`). The backend reports
/// an avatar's own contact with the avatar as side A and **no body**, so an
/// avatar side is the one with an invalid body (`JoltScene.cs` 3351, 3359).
pub struct ContactReport {
    pub phase: ContactPhase,
    pub child_a: u32,
    pub user_a: u32,
    pub child_b: u32,
    pub user_b: u32,
    pub body_a: bool,
    pub body_b: bool,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub relative_speed: f32,
}

#[derive(Clone, Copy)]
pub struct Actor {
    pub id: u32,
    pub subscribed: bool,
    pub physical: bool,
    pub awake: bool,
    /// `JoltPrim.IsVolumeDetectPart`, the flag `IsVolumeDetectPrim` reads
    /// (`JoltScene.cs` 3431-3432). A volume detector's contacts go to the
    /// detector alone: the part it passes through is not told (Q144). Read
    /// through `_framePrims` only, so an avatar never carries one (Q152).
    pub volume_detect: bool,
    /// The id resolves through `JoltScene._frameAvatars` (3287-3292), a
    /// subscribed `JoltCharacter`, and therefore not through `_framePrims`.
    /// Q152: an avatar is told its own contact, is not held when it falls
    /// asleep, and is not published a `CollisionScore`.
    pub avatar: bool,
}

pub struct FrameInput {
    pub time: f64,
    pub merge_substeps: bool,
    pub overflow: bool,
    /// Resolved `JoltScene._contactBufMax`. Extra actors and contacts are dropped.
    pub capacity: usize,
    pub actors: Vec<Actor>,
    pub contacts: Vec<ContactReport>,
}

#[derive(Clone)]
pub struct Delivery {
    pub prim: u32,
    pub colliders: Vec<(u32, KeptContact)>,
    /// True when this delivery is for an avatar, false for a prim. The scene
    /// routes avatar deliveries to `PhysicsCollisionUpdate` and prim deliveries
    /// to `PhysicsCollision`. Q842b2 (P4.20d2b).
    pub avatar: bool,
}

#[derive(Default)]
pub struct FrameOutput {
    pub sends: Vec<Delivery>,
    /// The collision plane each avatar this frame told now carries, by local id
    /// (`ScenePresence.cs` 5708-5733). An avatar the frame did not tell is not
    /// listed and keeps the plane it already had.
    pub planes: Vec<(u32, [f32; 4])>,
    /// [`TOP_COLLIDER_CAP`] highest-scored prims, highest first
    /// (`JoltScene.cs` 3705-3718), the same order and the same cap.
    pub top: Vec<(u32, i32)>,
    pub scores: Vec<(u32, i32)>,
    pub tracked: Vec<u32>,
    pub current: Vec<Delivery>,
}

#[derive(Clone)]
struct EventSet {
    colliders: BTreeMap<u32, KeptContact>,
    /// The collider ids in the order the frame's contact reports first named
    /// them, which is the enumeration order of the pin's own
    /// `CollisionEventUpdate.m_objCollisionList`: `AddCollider`
    /// (`PhysicsActor.cs` 137-155 at Pin9) reaches it through
    /// `CollectionsMarshal.GetValueRefOrAddDefault`, so a first report inserts
    /// and a repeat keeps its place, and nothing removes an entry.
    ///
    /// The map above answers the lookups; this list answers the order. Both
    /// doors build their stored list by appending while they walk that
    /// enumeration — `RaiseCollisionScriptEvents` (`ScenePresence.cs` 7257 and
    /// 7281 at Pin9, 7267 and 7291 at Pin10, stored at 7355 and 7365) and
    /// `SceneObjectPart.PhysicsCollision` (`SceneObjectPart.cs` 3027 and 3050
    /// at both pins, stored at 3127) — and `CreateColliderArgs`
    /// (`ScenePresence.cs` 7153 at Pin9, 7163 at Pin10) then fills an
    /// attachment's detect entries in the stored list's order, so a set
    /// delivered in id order would answer a different `llDetected*` index from
    /// the one the pin answers. Q842b2.
    order: Vec<u32>,
    identity: u64,
}

impl EventSet {
    /// The kept contacts in the order the frame's reports first named them,
    /// which is the order the pin's dictionary enumerates in. `order` and the
    /// map's keys are the same set by construction: `add_point` is the only
    /// inserter, it appends to both on a first report and to neither on a
    /// repeat, and `hold_all` clones the pair.
    fn contacts(&self) -> impl Iterator<Item = (u32, KeptContact)> + '_ {
        debug_assert_eq!(self.order.len(), self.colliders.len());
        self.order
            .iter()
            .filter_map(|id| self.colliders.get(id).map(|contact| (*id, *contact)))
    }
}

/// The tracker's accumulate, hold and end decisions, plus one dispatch frame.
pub struct ActorSets {
    current: BTreeMap<u32, EventSet>,
    previous: BTreeMap<u32, EventSet>,
    fresh: BTreeSet<u32>,
    collided_last: BTreeSet<u32>,
    scores: BTreeMap<u32, i32>,
    prev_scored: BTreeSet<u32>,
    last_sent: BTreeMap<u32, f64>,
    now: f64,
    next_identity: u64,
}

impl ActorSets {
    pub fn new() -> Self {
        Self {
            current: BTreeMap::new(),
            previous: BTreeMap::new(),
            fresh: BTreeSet::new(),
            collided_last: BTreeSet::new(),
            scores: BTreeMap::new(),
            prev_scored: BTreeSet::new(),
            last_sent: BTreeMap::new(),
            now: 0.0,
            next_identity: 1,
        }
    }

    /// `_frameIds` (`JoltScene.cs` 3260-3277, Pin9), read **before**
    /// [`Self::dispatch`] runs `BeginFrame`: every prim this frame can touch.
    /// Both struck parts of each contact the drain holds, last frame's
    /// `CollidedLastFrame`, the collider keys of last frame's sets — what last
    /// frame's prims touched, held if asleep — and last frame's scored prims.
    /// The pin resolves them against `_prims` under one lock into a reused
    /// per-frame map; this hands the ids out and the scene resolves them, so
    /// the list is bounded by the frame's contacts and the tracker's own state
    /// and not by the region's part count.
    ///
    /// Sorted, where the pin enumerates a `HashSet<uint>` in no order at all.
    /// Nothing reads the order: every consumer looks an id up, and the two
    /// lists that are ordered — the scores and the top colliders — are sorted
    /// after this returns.
    ///
    /// An `End` report contributes nothing, as the pin's loop skips it, and a
    /// struck part of 0 — the terrain, whose record carries `UserData = 0u`
    /// (`JoltPhysicsBackend.cs` 4590, Pin9) — is an id no prim resolves.
    #[must_use]
    pub fn frame_ids(&self, contacts: &[ContactReport]) -> Vec<u32> {
        let mut ids: BTreeSet<u32> = BTreeSet::new();
        for contact in contacts {
            if contact.phase == ContactPhase::End {
                continue;
            }
            ids.insert(contact.child_a);
            ids.insert(contact.child_b);
        }
        ids.extend(self.collided_last.iter().copied());
        for set in self.current.values() {
            ids.extend(set.colliders.keys().copied());
        }
        ids.extend(self.scores.keys().copied());
        ids.into_iter().collect()
    }

    /// Replay one `DispatchContacts` call. Avatar delivery is P3.18c. A
    /// volume-detect actor is the `detector_a`/`detector_b` gate of
    /// `JoltScene.cs` 3327-3339 (Q144): its contacts reach it alone.
    ///
    /// The allocations follow the admitted actors and contacts, never
    /// `capacity`: a larger cap only admits more of what the frame already
    /// holds. A production frame comes from the Jolt contact buffer that
    /// `physics.contacts` bounds (`JoltScene._contactBufMax`). Finding F107's
    /// 6,442,450,944-byte allocation was the harness's own vector: it read a
    /// contact count of 1,160,192,605 from mutated bytes and pushed that many
    /// 48-byte reports before this call ran.
    pub fn dispatch(&mut self, frame: &FrameInput) -> FrameOutput {
        self.begin_frame();
        self.now = frame.time;
        let capacity = frame.capacity;
        let configured = u64::try_from(capacity).unwrap_or(u64::MAX);
        let mut overflow = frame.overflow;
        let mut actor_n = frame.actors.len();
        let mut contact_n = frame.contacts.len();
        if actor_n > capacity {
            drop_bound(
                PHYSICS_CONTACTS,
                Kind::Hard,
                configured,
                u64::try_from(actor_n).unwrap_or(u64::MAX),
                "physics.collision",
            );
            actor_n = capacity;
            overflow = true;
        }
        if contact_n > capacity {
            drop_bound(
                PHYSICS_CONTACTS,
                Kind::Hard,
                configured,
                u64::try_from(contact_n).unwrap_or(u64::MAX),
                "physics.collision",
            );
            contact_n = capacity;
            overflow = true;
        }
        let admitted_actors = &frame.actors[..actor_n];
        let admitted_contacts = &frame.contacts[..contact_n];
        let actors = actor_map(admitted_actors);
        let mut pairs = HashSet::new();
        for contact in admitted_contacts {
            if contact.phase == ContactPhase::End {
                continue;
            }
            if frame.merge_substeps && !pairs.insert(pair_key(contact.child_a, contact.child_b)) {
                continue;
            }
            self.count_contact(contact.child_a);
            self.count_contact(contact.child_b);
            let point = KeptContact {
                position: contact.point,
                normal: contact.normal,
                relative_speed: contact.relative_speed,
                // A prim's contact takes the three-argument `ContactPoint`
                // constructor, which sets `CharacterFeet` true
                // (`PhysicsActor.cs` 87). Only the avatar's own contacts carry
                // the report's strict test.
                feet: true,
            };
            // Q144 (`JoltScene.cs` 3327-3339). A volume detector's contacts go
            // to the detector alone, so each side is told only when the *other*
            // side is not a detector; what passes through it is not told. The
            // struck part on each side is the child user data - the compound
            // child a welded linkset reports - and the other side is named by
            // its body: the root of a physical linkset, any other prim as
            // itself. Both read the frame's resolved actors, as
            // `IsVolumeDetectPrim` and `IsSubscribedPrim` read `_framePrims`.
            let detector_a = is_volume_detect(&actors, contact.child_a);
            let detector_b = is_volume_detect(&actors, contact.child_b);
            if !detector_b && is_subscribed_prim(&actors, contact.child_a) {
                self.add_collider(contact.child_a, contact.user_b, point);
            }
            if !detector_a && is_subscribed_prim(&actors, contact.child_b) {
                let mut toward_b = point;
                toward_b.normal = negate(contact.normal);
                self.add_collider(contact.child_b, contact.user_a, toward_b);
            }
            // Q152 (`JoltScene.cs` 3351-3362). An avatar's own contact: the
            // backend reports the avatar as side A with no body, and the touched
            // body, the terrain (0) or another avatar as side B. The avatar is
            // told, and names land as 0 and an object by its root - the body's
            // own user data, as the prim path names it. The normal points from
            // the avatar into what it touches, so the feet test reads the
            // report's Z directly (3353).
            if !detector_b && !contact.body_a && is_frame_avatar(&actors, contact.child_a) {
                let mut into_b = point;
                into_b.feet = contact.normal[2] < -AVATAR_FEET_NORMAL_Z;
                self.add_collider(contact.child_a, contact.user_b, into_b);
            }
            // Two avatars meeting. Jolt finds the contact only in the update of
            // the avatar that meets the other, and the first to update may move
            // away ahead of the other, so the other is told too (3355-3358), as
            // ubODE tells both sides. The second recipient gets the reversed
            // normal (3361) and its own feet test on that reversed normal, which
            // is the report's Z above `AvatarFeetNormalZ`. Neither side's body is
            // valid, so an avatar touching a prim never reaches this branch.
            if !contact.body_a
                && !contact.body_b
                && is_frame_avatar(&actors, contact.child_a)
                && is_frame_avatar(&actors, contact.child_b)
            {
                let mut toward_a = point;
                toward_a.normal = negate(contact.normal);
                toward_a.feet = -contact.normal[2] < -AVATAR_FEET_NORMAL_Z;
                self.add_collider(contact.child_b, contact.user_a, toward_a);
            }
        }
        self.hold_asleep(&actors);
        let mut current_sends = Vec::new();
        let mut current_planes = Vec::new();
        let ids: Vec<u32> = self.current.keys().copied().collect();
        for prim in ids {
            let Some(set) = self.current.get(&prim).cloned() else {
                continue;
            };
            // Q152 (`JoltScene.cs` 3385-3395). The gate is not one rule. A part's
            // repeats keep the collision event's documented rate, so it goes
            // through `ShouldDeliverToPart`; an avatar's update is the collision
            // plane under the feet and impact damage, which "must not lag", so it
            // goes through `ShouldDeliver` and its 0.13 s window is never opened
            // for it (`CollisionFrameTracker.cs` 55-58, 168-183).
            let avatar = is_frame_avatar(&actors, prim);
            if !avatar && !actors.contains_key(&prim) {
                continue;
            }
            let sent = if avatar {
                self.should_deliver(prim, &set)
            } else {
                self.should_deliver_to_part(prim, &set)
            };
            if !sent {
                continue;
            }
            if avatar {
                current_planes.push((prim, collision_plane(set.colliders.values().copied())));
            }
            current_sends.push(delivery(prim, &set, avatar));
        }
        current_sends.sort_by_key(|send| send.prim);
        let ended = self.end_frame(overflow, capacity);
        let mut end_sends = Vec::new();
        let mut end_planes = Vec::new();
        for prim in ended {
            // `JoltScene.cs` 3401-3407: the empty update goes to a subscribed
            // prim and, failing that, to an avatar in `_frameAvatars`. An
            // unsubscribed character is in neither, so it is not told.
            let avatar = is_frame_avatar(&actors, prim);
            if is_subscribed_prim(&actors, prim) || avatar {
                if avatar {
                    // An empty set is `coldata.Count == 0`, which sets the plane
                    // back to unit W (5708-5709).
                    end_planes.push((prim, UNIT_W));
                }
                end_sends.push(Delivery {
                    prim,
                    colliders: Vec::new(),
                    avatar,
                });
            }
        }
        end_sends.sort_by_key(|send| send.prim);
        let mut sends = current_sends;
        sends.extend(end_sends);
        let mut planes = current_planes;
        planes.extend(end_planes);
        planes.sort_by_key(|(id, _)| *id);
        let mut scores = Vec::new();
        for actor in admitted_actors {
            // `JoltScene.cs` 3409-3415 publishes `CollisionScore` on
            // `_framePrims` only. A character's count stays in the tracker and
            // reaches no prim, so `GetTopColliders` never names an avatar.
            if actor.avatar {
                continue;
            }
            scores.push((actor.id, self.scores.get(&actor.id).copied().unwrap_or(0)));
        }
        scores.sort_by_key(|(id, _)| *id);
        // `GetTopColliders` (3705-3718) scores every prim it holds whose
        // `CollisionScore` is above zero, in `_prims` order, and hands the list
        // to `TopColliders` with the cap.
        let scored: Vec<(u32, i32)> = scores
            .iter()
            .filter(|(_, score)| *score > 0)
            .copied()
            .collect();
        let top = top_colliders(&scored, TOP_COLLIDER_CAP);
        let current = self
            .current
            .iter()
            .map(|(prim, set)| delivery(*prim, set, false))
            .collect();
        FrameOutput {
            sends,
            planes,
            top,
            scores,
            tracked: self.collided_last.iter().copied().collect(),
            current,
        }
    }

    fn begin_frame(&mut self) {
        std::mem::swap(&mut self.current, &mut self.previous);
        self.current.clear();
        self.fresh.clear();
        self.prev_scored = self.scores.keys().copied().collect();
        self.scores.clear();
    }

    fn count_contact(&mut self, struck: u32) {
        if struck == 0 {
            return;
        }
        let entry = self.scores.entry(struck).or_insert(0);
        *entry = entry.wrapping_add(1);
    }

    fn add_collider(&mut self, prim: u32, collider: u32, contact: KeptContact) {
        self.fresh.insert(prim);
        self.hold(prim, collider, contact);
    }

    fn hold(&mut self, prim: u32, collider: u32, contact: KeptContact) {
        if !self.current.contains_key(&prim) {
            let identity = self.next_identity;
            self.next_identity = self.next_identity.wrapping_add(1);
            self.current.insert(
                prim,
                EventSet {
                    colliders: BTreeMap::new(),
                    order: Vec::new(),
                    identity,
                },
            );
        }
        let Some(set) = self.current.get_mut(&prim) else {
            return;
        };
        add_point(set, collider, contact);
    }

    fn hold_all(&mut self, prim: u32, last: &EventSet) {
        self.current.insert(prim, last.clone());
    }

    fn touches(&self, prim: u32, collider: u32) -> bool {
        self.current
            .get(&prim)
            .is_some_and(|set| set.colliders.contains_key(&collider))
    }

    fn hold_asleep(&mut self, actors: &BTreeMap<u32, Actor>) {
        let ids: Vec<u32> = self.previous.keys().copied().collect();
        for prim in ids {
            if !is_subscribed_prim(actors, prim) {
                continue;
            }
            let Some(last) = self.previous.get(&prim).cloned() else {
                continue;
            };
            if !self.current.contains_key(&prim) && all_asleep(actors, prim, &last) {
                self.hold_all(prim, &last);
                continue;
            }
            // The pin walks last frame's `m_objCollisionList` in its own
            // enumeration order (`JoltScene.cs` 3379 at Pin9, 3537 at Pin10),
            // so the held contacts land in this set in that order and not in id
            // order.
            for (collider, contact) in last.contacts() {
                if !self.touches(prim, collider) && still_asleep(actors, prim, collider) {
                    self.hold(prim, collider, contact);
                }
            }
        }
    }

    fn should_deliver(&self, prim: u32, set: &EventSet) -> bool {
        if self.fresh.contains(&prim) || !self.previous.contains_key(&prim) {
            return true;
        }
        let Some(last) = self.previous.get(&prim) else {
            return true;
        };
        if set.identity == last.identity {
            return set.colliders.len() == 1 && set.colliders.contains_key(&0);
        }
        if set.colliders.len() == 1 && set.colliders.contains_key(&0) {
            return true;
        }
        if set.colliders.len() != last.colliders.len() {
            return true;
        }
        set.colliders
            .keys()
            .any(|id| !last.colliders.contains_key(id))
    }

    fn should_deliver_to_part(&mut self, prim: u32, set: &EventSet) -> bool {
        if !self.should_deliver(prim, set) {
            return false;
        }
        if !names_object(set) {
            return true;
        }
        if let Some(last) = self.previous.get(&prim)
            && same_colliders(set, last)
            && let Some(sent) = self.last_sent.get(&prim)
            && self.now - sent < MIN_REPEAT_SECONDS - MIN_REPEAT_EPSILON
        {
            return false;
        }
        self.last_sent.insert(prim, self.now);
        true
    }

    fn end_frame(&mut self, overflow: bool, capacity: usize) -> Vec<u32> {
        if overflow {
            let fresh = self
                .current
                .keys()
                .filter(|id| !self.collided_last.contains(id))
                .count();
            let room = capacity.saturating_sub(self.collided_last.len());
            if fresh > room {
                drop_bound(
                    PHYSICS_CONTACTS,
                    Kind::Hard,
                    u64::try_from(capacity).unwrap_or(u64::MAX),
                    u64::try_from(self.collided_last.len().saturating_add(fresh))
                        .unwrap_or(u64::MAX),
                    "physics.collision",
                );
            }
            let mut left = room;
            for id in self.current.keys().copied() {
                if self.collided_last.contains(&id) {
                    continue;
                }
                if left == 0 {
                    break;
                }
                self.collided_last.insert(id);
                left -= 1;
            }
            self.retain_timestamps();
            return Vec::new();
        }
        let mut ended = Vec::new();
        let last: Vec<u32> = self.collided_last.iter().copied().collect();
        for id in last {
            if !self.current.contains_key(&id) {
                ended.push(id);
                self.last_sent.remove(&id);
            }
        }
        self.collided_last.clear();
        for id in self.current.keys() {
            self.collided_last.insert(*id);
        }
        self.retain_timestamps();
        ended.sort_unstable();
        ended
    }

    /// A refused id can be sent and still stay out of [`Self::collided_last`].
    /// Its timestamp would otherwise survive until a later frame that happens
    /// to retain it. Both stores stay on the ids the overflow rule kept.
    fn retain_timestamps(&mut self) {
        self.last_sent
            .retain(|id, _| self.collided_last.contains(id));
    }
}

impl Default for ActorSets {
    fn default() -> Self {
        Self::new()
    }
}

/// A collision sound. `started` is false when the same collider was already
/// touching. The first compare is the double literal `0.2`. The second is the
/// float literal on the play path.
pub fn collision_sound(speed_bits: u32, started: bool) -> bool {
    if !started {
        return false;
    }
    let speed = f32::from_bits(speed_bits).abs();
    if f64::from(speed) <= 0.2 {
        return false;
    }
    speed >= 0.2
}

/// `ScenePresence.PhysicsCollisionUpdate`'s collision plane
/// (`ScenePresence.cs` 5708-5733 at Pin9 `41f18f983b`; the block is
/// byte-identical at Pin10 `7dbaf74dd6`, 5718-5743).
///
/// The pin walks the contacts and keeps the one flagged `CharacterFeet` whose
/// `Position.Z` is lowest, against a running maximum that starts at
/// `float.MaxValue` and a strict `<` (5712-5724). It then turns that contact's
/// normal over and builds `Vector4(normal, position · normal)` (5728-5729).
/// When nothing qualifies the maximum is still `float.MaxValue` and the plane is
/// unit W (5731-5732): a contact that is not at the feet, and an empty set
/// (5708-5709), do not tilt it. `lowest.SurfaceNormal` and `lowest.Position`
/// start at `Vector3.Zero` (5713-5714), which is why the early return below is
/// the only thing that can observe them.
///
/// `colliders` is the delivered set. The pin reads a
/// `Dictionary<uint, ContactPoint>`, whose enumeration order .NET does not
/// guarantee and which is insertion order while the set has not had a removal,
/// so two qualifying contacts at the same Z go to whichever was reported first
/// there. Ferroan keeps the collider-id order, and no case in the recording has
/// two qualifying contacts at the same Z, so nothing observed observes the
/// difference either way. [D239](../../../docs/DECISIONS.md) records that as
/// accepted and not recorded; the row names no tie for the plane, only for the
/// top-collider ordering below.
pub fn collision_plane(colliders: impl Iterator<Item = KeptContact>) -> [f32; 4] {
    let mut position = [0.0f32; 3];
    let mut normal = [0.0f32; 3];
    let mut max_z = f32::MAX;
    for contact in colliders {
        if contact.feet && contact.position[2] < max_z {
            position = contact.position;
            normal = contact.normal;
            max_z = contact.position[2];
        }
    }
    if max_z == f32::MAX {
        return UNIT_W;
    }
    let normal = negate(normal);
    [normal[0], normal[1], normal[2], dot(position, normal)]
}

/// The dot `ScenePresence.cs` 5729 reads:
/// `lowest.Position.Dot(lowest.SurfaceNormal)`, on an `OpenMetaverse.Vector3`.
///
/// Ferroan sums the three products left to right, and no recorded case tells
/// that from any other order. Every plane the recording carries but the unit-W
/// ones has a level normal, so two of the three products are a signed zero and
/// the third is the whole answer; the tie at `avatar-two-points`'s W is in the
/// Z product alone. `OpenMetaverse.Vector3` reaches the oracle as a binary
/// package reference and not as source in the pin, so its own order is not
/// readable here either. A tilted surface is the case that would tell them
/// apart, and none is recorded.
fn dot(position: [f32; 3], normal: [f32; 3]) -> f32 {
    position[0] * normal[0] + position[1] * normal[1] + position[2] * normal[2]
}

/// `CollisionFrameTracker.TopColliders` (`CollisionFrameTracker.cs` 123-130) as
/// `JoltScene.GetTopColliders` calls it (3705-3718): the `cap` highest-scored
/// entries, highest first, and nothing whose score is not above zero.
///
/// The pin's `List.Sort` is not a stable sort, but a range of sixteen entries or
/// fewer takes its insertion-sort path, which is stable, and every recorded set
/// is that small. Ferroan sorts stably over the frame's actors in id order, the
/// same order `_prims` enumerates in, so a tie keeps the order the actors came
/// in on both sides. Above the threshold the pin's answer is a partition order
/// and not a rule, which [D238](../../../docs/DECISIONS.md) records as accepted and
/// not recorded.
pub fn top_colliders(scored: &[(u32, i32)], cap: usize) -> Vec<(u32, i32)> {
    let mut sorted = scored.to_vec();
    sorted.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    sorted.truncate(cap);
    sorted
}

fn actor_map(actors: &[Actor]) -> BTreeMap<u32, Actor> {
    actors.iter().map(|actor| (actor.id, *actor)).collect()
}

/// `IsSubscribedPrim` (`JoltScene.cs` 3428-3429): an id that resolves this
/// frame to a *prim* that currently has a collision-script subscription. A
/// character is not in `_framePrims`, so it is never a subscribed prim, and the
/// asleep hold (3370-3382) and the score publication (3409-3415) skip it.
fn is_subscribed_prim(actors: &BTreeMap<u32, Actor>, id: u32) -> bool {
    actors
        .get(&id)
        .is_some_and(|actor| !actor.avatar && actor.subscribed)
}

/// `_frameAvatars` (`JoltScene.cs` 3287-3292), which the scene builds from the
/// subscribed characters only: `if (a.SubscribedEvents())`. An unsubscribed
/// character resolves to nothing here, takes no update and is not told, exactly
/// as an unresolvable LocalID takes none.
fn is_frame_avatar(actors: &BTreeMap<u32, Actor>, id: u32) -> bool {
    actors
        .get(&id)
        .is_some_and(|actor| actor.avatar && actor.subscribed)
}

/// `IsVolumeDetectPrim` (`JoltScene.cs` 3431-3432): an id that resolves this
/// frame to a prim flagged `_isVolumeDetect`. An id the frame did not resolve
/// is not a detector, as an unresolvable LocalID is not a subscribed prim, and a
/// character is not in `_framePrims` either, so an avatar side never carries the
/// flag however the case described it (Q152).
fn is_volume_detect(actors: &BTreeMap<u32, Actor>, id: u32) -> bool {
    actors
        .get(&id)
        .is_some_and(|actor| !actor.avatar && actor.volume_detect)
}

fn pair_key(a: u32, b: u32) -> u64 {
    if a <= b {
        ((a as u64) << 32) | u64::from(b)
    } else {
        ((b as u64) << 32) | u64::from(a)
    }
}

fn negate(normal: [f32; 3]) -> [f32; 3] {
    [-normal[0], -normal[1], -normal[2]]
}

fn names_object(set: &EventSet) -> bool {
    set.colliders.keys().any(|id| *id != 0)
}

fn same_colliders(a: &EventSet, b: &EventSet) -> bool {
    a.colliders.len() == b.colliders.len()
        && a.colliders.keys().all(|id| b.colliders.contains_key(id))
}

fn all_asleep(actors: &BTreeMap<u32, Actor>, prim: u32, set: &EventSet) -> bool {
    set.colliders
        .keys()
        .all(|collider| still_asleep(actors, prim, *collider))
}

/// `JoltScene.StillTouchingAsleep` (3538-3550). Both sides must resolve through
/// `_framePrims`: the pin's own comment is "An avatar, or a prim that has gone,
/// ends it", and a prim touching an avatar names the avatar's LocalID as its
/// collider (`JoltScene.cs` 3337, the body's user data), so without the `avatar`
/// test a resting prim beside a sleeping character would hold a contact the pin
/// ends (Q152). The pin types its `prim` as a `JoltPrim` and so cannot be handed
/// an avatar; this map holds both kinds, which is why the same test sits on both
/// sides. `hold_asleep` skips every id `is_subscribed_prim` refuses, so the
/// first of the two is a guard its caller already upholds. It stays because the
/// pin's comment reads "neither side is awake" and the two sides read alike.
fn still_asleep(actors: &BTreeMap<u32, Actor>, prim: u32, collider: u32) -> bool {
    let Some(actor) = actors.get(&prim) else {
        return false;
    };
    if actor.avatar || actor.awake {
        return false;
    }
    if collider == 0 {
        return actor.physical;
    }
    let Some(other) = actors.get(&collider) else {
        return false;
    };
    if other.avatar || other.awake {
        return false;
    }
    actor.physical || other.physical
}

fn add_point(set: &mut EventSet, id: u32, contact: KeptContact) {
    if let Some(current) = set.colliders.get_mut(&id) {
        // A repeat of a collider the set already names keeps its place, as
        // `GetValueRefOrAddDefault` keeps it (`PhysicsActor.cs` 139 at both
        // pins) and as the pin's own `AddCollider` keeps it.
        if current.relative_speed.abs() < contact.relative_speed.abs() {
            current.relative_speed = contact.relative_speed;
        }
        return;
    }
    set.colliders.insert(id, contact);
    set.order.push(id);
}

fn delivery(prim: u32, set: &EventSet, avatar: bool) -> Delivery {
    Delivery {
        prim,
        colliders: set.contacts().collect(),
        avatar,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Actor, ActorSets, ContactPhase, ContactReport, FrameInput, FrameOutput, KeptContact,
        MIN_REPEAT_SECONDS, TOP_COLLIDER_CAP, UNIT_W, collision_plane, collision_sound,
        top_colliders,
    };

    #[test]
    fn actor_sets_match_the_pinned_dispatch() {
        let root =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jolt-file");
        let manifest = std::fs::read_to_string(root.join("manifest.txt")).expect("manifest");
        assert!(manifest.lines().any(|line| line == "collision"));
        // Q152: the three pin files the avatar block reads and the plane is
        // built from. A regeneration that dropped one from the manifest would
        // leave the recording citing a file the oracle no longer compiles.
        for source in [
            "compile OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.cs",
            "compile OpenSim.Region.PhysicsModules.SharedBase/PhysicsActor.cs",
            "compile OpenSim.Region.Framework/Scenes/ScenePresence.cs",
        ] {
            assert!(
                manifest.lines().any(|line| line == source),
                "manifest lost {source}"
            );
        }
        let text = std::fs::read_to_string(root.join("collision/replay.txt")).expect("replay");
        assert!(text.contains("source JoltScene.cs 3253-3416\n"));
        assert!(text.contains("tracker CollisionFrameTracker.cs 45-212\n"));
        assert!(text.contains("asleep JoltScene.cs 3541-3549\n"));
        assert!(text.contains("source_detect JoltScene.cs 3325-3362\n"));
        assert!(text.contains("detector JoltScene.cs 3431-3432 JoltPrim.cs 2225 2271\n"));
        assert!(text.contains("sound SceneObjectPart.cs 3036-3062\n"));
        // Q152 (P3.18c). The avatar block, the threshold it reads, the frame map
        // it resolves through, the report shapes the backend gives it, the plane
        // the scene builds from what it delivered, the protected-avatar branch
        // and the top-collider query are all named in the recording, so a
        // regeneration that dropped the block fails here instead of quietly
        // replaying fewer behaviours.
        assert!(text.contains("source_avatar JoltScene.cs 3351-3362\n"));
        assert!(text.contains("feet JoltScene.cs 3424 3353 3361\n"));
        assert!(text.contains("frame_avatars JoltScene.cs 3285-3293\n"));
        assert!(text.contains("avatar_gate JoltScene.cs 3385-3407\n"));
        assert!(text.contains("avatar_report JoltPhysicsBackend.cs 3195-3216 3718-3739\n"));
        assert!(text.contains("contact_point PhysicsActor.cs 73-98 137-155\n"));
        assert!(text.contains("plane ScenePresence.cs 5708-5733\n"));
        assert!(text.contains("protected ScenePresence.cs 5738-5739\n"));
        assert!(text.contains("damage_walk ScenePresence.cs 5744-5786\n"));
        assert!(
            text.contains("topcolliders JoltScene.cs 3705-3718 CollisionFrameTracker.cs 123-130\n")
        );
        assert!(text.contains("native not_called\n"));
        assert!(text.contains("scripts not_called\n"));
        let min_repeat = value(&text, "min_repeat ");
        assert_eq!(min_repeat, format!("{:016X}", MIN_REPEAT_SECONDS.to_bits()));
        assert_eq!(
            value(&text, "threshold_float "),
            format!("{:08X}", 0.2f32.to_bits())
        );
        let capacity: usize = value(&text, "contact_cap ").parse().expect("contact cap");
        // JoltScene.cs:308, before AddRegion replaces the field.
        assert_eq!(capacity, 2048);

        let mut cases = text.split("\ncase ");
        let _header = cases.next().expect("header");
        let mut seen: Vec<&str> = Vec::new();
        for case_body in cases {
            let (name, body) = case_body.split_once('\n').expect("case name");
            seen.push(name);
            if name == "sound" {
                assert_sounds(body);
                continue;
            }
            let mut replay = ActorSets::new();
            for frame_text in body
                .split("endframe\n")
                .filter(|part| part.contains("frame "))
            {
                let input = parse_frame(frame_text, capacity);
                let output = replay.dispatch(&input);
                let got = format_output(&output);
                let expected = output_section(frame_text);
                assert!(
                    expected.starts_with("phase current\n"),
                    "case {name} keeps the current phase first"
                );
                assert!(
                    expected.contains("\nphase end\n"),
                    "case {name} keeps the end phase"
                );
                assert_eq!(got, expected, "case {name}");
                assert_case_shape(name, &input, &output);
                assert_send_avatars(name, &input, &output);
            }
        }
        // Q144's cases must be in the recording. A regeneration that dropped one
        // would leave the struck-child naming or the detector rule unproven while
        // the suite still went green, so the names are required, not optional.
        // Q152 adds the avatar block and the top-collider query on the same rule:
        // `avatar-pair` and `avatar-pair-one-sided` are the two recipients,
        // `avatar-feet-threshold` the strict −0.49/−0.50/−0.51 test,
        // `avatar-two-points` the lowest qualifying contact,
        // `avatar-descending` the order a set is delivered in (Q842b2),
        // `avatar-no-feet`
        // unit W, `avatar-root-naming` land and root naming, `avatar-repeat-window`
        // the every-heartbeat gate an avatar gets and a prim does not,
        // `avatar-sleeps` the hold that refuses a character, the three
        // protected-avatar cases the branch before damage, and the two
        // top-collider cases its ordering.
        for required in [
            "linkset-hit",
            "linkset-hit-both",
            "sensor-detector-a",
            "sensor-detector-b",
            "sensor-both",
            "sensor-release",
            "sensor-linkset",
            "avatar-pair",
            "avatar-pair-one-sided",
            "avatar-feet-threshold",
            "avatar-two-points",
            "avatar-descending",
            "avatar-repeat-window",
            "avatar-no-feet",
            "avatar-root-naming",
            "avatar-sleeps",
            "avatar-protected",
            "avatar-unprotected",
            "avatar-viewer-god",
            "topcollider-tie",
            "topcollider-overflow",
        ] {
            assert!(
                seen.contains(&required),
                "the recording lost case {required}"
            );
        }
    }

    /// Q842b2's order leg, on a frame this module builds rather than one the
    /// recording carries.
    ///
    /// The pin's `CollisionEventUpdate.m_objCollisionList` is filled by
    /// `AddCollider` (`PhysicsActor.cs` 137-155 at both pins) through
    /// `CollectionsMarshal.GetValueRefOrAddDefault` (139), which inserts on a
    /// first report and keeps a repeat's place, and nothing removes an entry, so
    /// it enumerates in first-reported order. Both doors append to the list they
    /// store while walking that enumeration — `RaiseCollisionScriptEvents`
    /// (`ScenePresence.cs` 7257 and 7281 at Pin9, 7267 and 7291 at Pin10,
    /// stored at 7355 and 7365) and `SceneObjectPart.PhysicsCollision`
    /// (`SceneObjectPart.cs` 3027 and 3050 at both, stored at 3127) — and
    /// `CreateColliderArgs` (`ScenePresence.cs` 7153 at Pin9, 7163 at Pin10)
    /// fills an attachment's detect entries in the stored order, so which object
    /// answers `llDetected0` is the order's first name.
    ///
    /// The reports here descend, 72 then 31, which is the case that tells the
    /// two orders apart: an id-ordered delivery stores `[31, 72]` and answers
    /// index zero from 31. The third report repeats 31 faster, and a repeat keeps
    /// its place while taking the faster of the two speeds, which is
    /// `AddCollider`'s own `ex` branch at 140-152. The recorded case
    /// `avatar-descending` carries the same frame through the pin.
    #[test]
    fn the_delivery_keeps_the_order_the_reports_first_named() {
        let mut replay = ActorSets::new();
        let output = replay.dispatch(&FrameInput {
            time: 0.0,
            merge_substeps: false,
            overflow: false,
            capacity: 8,
            actors: vec![avatar(100), actor(72), actor(31)],
            contacts: vec![
                avatar_contact(100, 72, 3.0, 0.1),
                avatar_contact(100, 31, 10.0, 0.25),
                avatar_contact(100, 31, 10.0, 0.75),
            ],
        });
        let send = output
            .sends
            .iter()
            .find(|send| send.prim == 100)
            .expect("the avatar's delivery");
        assert!(
            send.avatar,
            "a character's delivery was flagged for the part door"
        );
        assert_eq!(
            send.colliders.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![72, 31],
            "the avatar's colliders were put in id order rather than report order"
        );
        let speed = |id: u32| {
            send.colliders
                .iter()
                .find(|(other, _)| *other == id)
                .expect("collider")
                .1
                .relative_speed
        };
        assert_eq!(
            (speed(72), speed(31)),
            (0.1, 0.75),
            "the repeat of 31 moved, or lost the faster of the two speeds"
        );
        // The held snapshot carries the same order, because it is the same set
        // and the frame's next drain reads it back.
        let held = output
            .current
            .iter()
            .find(|set| set.prim == 100)
            .expect("the avatar's held set");
        assert_eq!(
            held.colliders.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![72, 31],
            "the held set lost the report order the delivery kept"
        );
    }

    /// The plane's selection (`ScenePresence.cs` 5717-5733), on values whose
    /// bits are exact so the assertion is about which contact won and not about
    /// a rounding. The replay proves the same selection against the pin; this
    /// names the three cases the row asks for and the two the pin's own
    /// initialisers make observable.
    #[test]
    fn the_plane_selects_the_lowest_qualifying_contact() {
        let contact = |z: f32, normal_z: f32, feet: bool| KeptContact {
            position: [0.0, 0.0, z],
            normal: [0.0, 0.0, normal_z],
            relative_speed: 0.0,
            feet,
        };
        // An empty set is unit W from 5708-5709, and a set whose contacts are
        // none of them at the feet leaves the running maximum at
        // `float.MaxValue` and gives unit W from 5731-5732. Both branches, one
        // answer.
        assert_eq!(collision_plane(std::iter::empty()), UNIT_W);
        assert_eq!(
            collision_plane([contact(2.0, -0.5, false), contact(1.0, 0.0, false)].into_iter()),
            UNIT_W
        );
        // One qualifying contact: the normal turns over and W is the point
        // dotted with the turned normal (5728-5729).
        assert_eq!(
            collision_plane([contact(2.0, -0.5, true)].into_iter()),
            [0.0, 0.0, 0.5, 1.0]
        );
        // Two qualifying points. The position decides, not the normal and not
        // the order they were added: the lower Z wins whichever came first, and
        // a lower Z that is not at the feet loses to a higher Z that is.
        let high = contact(4.0, -0.75, true);
        let low = contact(3.0, -0.5, true);
        let wall = contact(1.0, 0.0, false);
        assert_eq!(
            collision_plane([high, low].into_iter()),
            [0.0, 0.0, 0.5, 1.5]
        );
        assert_eq!(
            collision_plane([low, high].into_iter()),
            [0.0, 0.0, 0.5, 1.5]
        );
        assert_eq!(
            collision_plane([high, low, wall].into_iter()),
            [0.0, 0.0, 0.5, 1.5]
        );
        assert_eq!(
            collision_plane([contact(4.0, -0.75, true), contact(3.0, 0.0, false)].into_iter()),
            [0.0, 0.0, 0.75, 3.0]
        );
    }

    /// `CollisionFrameTracker.TopColliders` (123-130) through
    /// `JoltScene.GetTopColliders` (3705-3718): the cap highest scores, highest
    /// first, a tie keeping the order the frame's actors came in, and the two
    /// lowest dropped when more prims scored than the cap holds.
    #[test]
    fn top_colliders_sort_descending_and_stop_at_the_cap() {
        let scored = [(1u32, 2i32), (2, 1), (3, 2), (4, 1)];
        assert_eq!(
            top_colliders(&scored, TOP_COLLIDER_CAP),
            vec![(1, 2), (3, 2), (2, 1), (4, 1)]
        );
        // The chain stands in for the cap probe D238 records and that no
        // recording builds: twenty-seven prims, the two ends scoring one and the
        // twenty-five in the middle scoring two, so the cap cuts exactly at the
        // tie and the two ends are the ones out. The order among the tied
        // twenty-five is not asserted, because the pin's is a partition order and
        // not a rule.
        let chain: Vec<(u32, i32)> = (1..=27u32)
            .map(|id| (id, if id == 1 || id == 27 { 1 } else { 2 }))
            .collect();
        let top = top_colliders(&chain, TOP_COLLIDER_CAP);
        assert_eq!(top.len(), TOP_COLLIDER_CAP);
        assert!(!top.contains(&(1, 1)));
        assert!(!top.contains(&(27, 1)));
        // A comparison read the other way round, or one that dropped from the
        // front, records a different list.
        assert_ne!(
            top_colliders(&scored, TOP_COLLIDER_CAP),
            vec![(2, 1), (4, 1), (1, 2), (3, 2)]
        );
        assert_eq!(top_colliders(&scored, 2).len(), 2);
    }

    fn assert_sounds(body: &str) {
        let mut probes = 0u32;
        for line in body.lines() {
            let Some(rest) = line.strip_prefix("probe ") else {
                continue;
            };
            let mut words = rest.split(' ');
            let _kind = words.next().expect("kind");
            let when = words.next().expect("when");
            let bits = u32::from_str_radix(words.next().expect("bits"), 16).expect("speed bits");
            let played = words.next().expect("played") == "1";
            let started = when == "fresh";
            assert_eq!(collision_sound(bits, started), played, "{line}");
            probes += 1;
        }
        assert!(probes > 8);
    }

    /// Q842b2 (P4.20d2b): the flag the frame's drain routes a delivery on agrees
    /// with the recording's own classification of the actor, over every recorded
    /// case. `Delivery.avatar` has no column in the recording and cannot have
    /// one: the pin's `DispatchContacts` hands a `ContactPoint` dictionary to
    /// `ScenePresence.PhysicsCollisionUpdate` or to `SceneObjectPart.PhysicsCollision`
    /// and never names the door on the delivery, because at the pin there is no
    /// delivery — the call is synchronous. What the recording does carry is the
    /// actor rows, whose last word is whether the id resolves through
    /// `JoltScene._frameAvatars` (`JoltScene.cs` 3285-3293 at Pin9, the
    /// subscribed characters only), and that is the set the pin's own dispatch
    /// tells through the avatar's door. So a rule that flagged a prim's delivery
    /// as an avatar's, or dropped the flag off an avatar's, reddens here over the
    /// recorded cases and not only over a hand-built input.
    fn assert_send_avatars(name: &str, input: &FrameInput, output: &FrameOutput) {
        for send in &output.sends {
            let frame_avatar = input
                .actors
                .iter()
                .any(|actor| actor.id == send.prim && actor.avatar && actor.subscribed);
            assert_eq!(
                send.avatar, frame_avatar,
                "case {name}: the delivery for {} is flagged for the wrong door",
                send.prim
            );
        }
    }

    fn assert_case_shape(name: &str, input: &FrameInput, output: &FrameOutput) {
        match name {
            "substep-merge" => {
                assert!(input.merge_substeps);
                assert_eq!(score(output, 1), 1);
                assert_eq!(score(output, 2), 1);
                assert_eq!(
                    send_speed(output, 1, 2),
                    input.contacts[0].relative_speed.to_bits()
                );
            }
            "substep-keep" => {
                assert!(!input.merge_substeps);
                assert_eq!(score(output, 1), 2);
                assert_eq!(score(output, 2), 2);
                assert_eq!(
                    send_speed(output, 1, 2),
                    input.contacts[1].relative_speed.to_bits()
                );
            }
            "end-ignored" => {
                assert!(output.sends.is_empty());
                assert!(output.tracked.is_empty());
                assert_eq!(score(output, 1), 0);
            }
            "held-terrain" if input.contacts.is_empty() => {
                assert!(send_names(output, 1, 0));
                assert!(output.tracked.contains(&1));
            }
            "awake-ground-ends" | "static-ground-ends" if input.contacts.is_empty() => {
                assert!(send_empty(output, 1));
            }
            "sleeping-pair" if input.contacts.is_empty() => {
                assert!(output.sends.is_empty());
                assert!(current_names(output, 4, 5));
                assert!(current_names(output, 5, 4));
                assert!(output.tracked.contains(&4) && output.tracked.contains(&5));
            }
            "waking-pair" if input.contacts.is_empty() => {
                assert!(send_empty(output, 4));
                assert!(send_empty(output, 5));
            }
            "overflow-partial" if input.overflow => {
                assert!(send_names(output, 1, 2));
                assert!(!send_names(output, 1, 3));
                assert!(
                    !output
                        .sends
                        .iter()
                        .any(|send| send.prim == 3 && send.colliders.is_empty())
                );
                assert!(
                    !output
                        .sends
                        .iter()
                        .any(|send| send.prim == 4 && send.colliders.is_empty())
                );
                for id in [3, 4, 5] {
                    assert!(output.tracked.contains(&id));
                }
            }
            "repeat-window" => {
                if (input.time - 100.0).abs() < 1e-15 {
                    assert!(send_names(output, 1, 2));
                }
            }
            // Q152 (`JoltScene.cs` 3385-3395). Two gates, not one. The second
            // frame is 0.05 s inside the 0.13 s window with the same collider
            // set, so the prim that names an object is held back and the avatar
            // is not: the scene reads an avatar's update for the collision plane
            // under the feet and for impact damage, which
            // `CollisionFrameTracker.cs` 55-58 says "must not lag". Putting both
            // sides on one gate loses the avatar's send here, and losing it
            // would stall the plane and the damage.
            "avatar-repeat-window" if input.time > 0.0 => {
                assert!(
                    send_names(output, 1, 2),
                    "the avatar is told again inside the prim's repeat window"
                );
                assert!(
                    !output.sends.iter().any(|send| send.prim == 2),
                    "the prim is held back by the repeat window"
                );
                // The reversed normal (0, 0, 1) dotted with the point (1, 0, 1).
                // The first two components are the negative zeros a reversed
                // 0.0 leaves, which `==` cannot tell from a positive one.
                let plane = output
                    .planes
                    .iter()
                    .find(|(id, _)| *id == 1)
                    .map(|(_, plane)| *plane);
                assert_eq!(plane, Some([-0.0, -0.0, 1.0, 1.0]));
            }
            "score-unsubscribed" => {
                assert!(send_names(output, 1, 2));
                assert!(!output.sends.iter().any(|send| send.prim == 2));
                assert_eq!(score(output, 1), 1);
                assert_eq!(score(output, 2), 1);
            }
            "phase-order" if input.time == 1.0 => {
                let pos = |prim: u32, empty: bool| {
                    output
                        .sends
                        .iter()
                        .position(|send| send.prim == prim && send.colliders.is_empty() == empty)
                        .expect("phase send")
                };
                let current_2 = pos(2, false);
                let current_3 = pos(3, false);
                let end_1 = pos(1, true);
                assert!(current_2 < current_3);
                assert!(current_3 < end_1);
            }
            // Q144 (P3.18b). The struck part is the report's child user data and
            // the other side is named by its body, so a linkset's root is scored
            // and tracked for nothing: only the struck child carries the hit.
            // Naming the other side by the child instead of the body, or
            // delivering to the root instead of the struck child, changes the
            // collider these assert.
            "linkset-hit" => {
                assert!(
                    send_names(output, 3, 5),
                    "link 3 is the struck part delivered to"
                );
                assert!(
                    send_names(output, 5, 1),
                    "the other side is named by the root"
                );
                assert!(
                    !output.sends.iter().any(|send| send.prim == 1),
                    "the root is not delivered to"
                );
                assert_eq!(
                    normal_bits(output, 3, 5),
                    [0, 0, 0x3F800000],
                    "side A keeps the normal"
                );
                assert_eq!(
                    normal_bits(output, 5, 1),
                    [0x80000000, 0x80000000, 0xBF800000],
                    "side B is given the reversed normal"
                );
                assert_eq!(score(output, 3), 1);
                assert_eq!(score(output, 5), 1);
                assert_eq!(score(output, 1), 0, "the root is not a struck part");
                assert_eq!(output.tracked, vec![3, 5]);
            }
            "linkset-hit-both" => {
                assert!(send_names(output, 3, 6));
                assert!(send_names(output, 7, 1));
                assert_eq!(score(output, 3), 1);
                assert_eq!(score(output, 7), 1);
                assert_eq!(score(output, 1), 0);
                assert_eq!(score(output, 6), 0);
                assert_eq!(output.tracked, vec![3, 7]);
            }
            // A volume detector's contacts go to the detector alone. Each case
            // puts the detector on one side, so reading the gate off the wrong
            // side drops the detector's own send or keeps the other one.
            "sensor-detector-a" => {
                assert!(send_names(output, 1, 2), "the detector is told");
                assert!(
                    !output.sends.iter().any(|send| send.prim == 2),
                    "what passes through it is not told"
                );
                assert_eq!(normal_bits(output, 1, 2), [0, 0, 0x3F800000]);
                assert_eq!(score(output, 1), 1, "both struck parts still score");
                assert_eq!(score(output, 2), 1);
                assert_eq!(output.tracked, vec![1]);
            }
            "sensor-detector-b" => {
                assert!(send_names(output, 2, 1), "the detector is told");
                assert!(
                    !output.sends.iter().any(|send| send.prim == 1),
                    "what passes through it is not told"
                );
                assert_eq!(
                    normal_bits(output, 2, 1),
                    [0x80000000, 0x80000000, 0xBF800000],
                    "the detector on side B is given the reversed normal"
                );
                assert_eq!(score(output, 1), 1);
                assert_eq!(score(output, 2), 1);
                assert_eq!(output.tracked, vec![2]);
            }
            "sensor-both" => {
                assert!(output.sends.is_empty(), "two detectors tell nobody");
                assert!(output.tracked.is_empty());
                assert!(output.current.is_empty());
                assert_eq!(score(output, 1), 1);
                assert_eq!(score(output, 2), 1);
            }
            "sensor-release" => {
                assert!(
                    !output.sends.iter().any(|send| send.prim == 2),
                    "the passed-through part is never tracked"
                );
                if (input.time - 21.0).abs() > 1e-15 {
                    assert!(send_names(output, 1, 2), "the detector keeps its set");
                }
                if (input.time - 21.0).abs() < 1e-15 {
                    let ends: Vec<u32> = output
                        .sends
                        .iter()
                        .filter(|send| send.colliders.is_empty())
                        .map(|send| send.prim)
                        .collect();
                    assert_eq!(ends, vec![1], "only the detector ends");
                }
            }
            // The detector flag the dispatcher reads is IsVolumeDetectPart,
            // which for a welded child is its root's. The fixture's column is
            // that resolved value read back off the prim, and the detector is
            // still delivered to: the gate suppresses the *other* side.
            "sensor-linkset" => {
                assert!(
                    input
                        .actors
                        .iter()
                        .any(|actor| actor.id == 3 && actor.volume_detect),
                    "the struck child resolves its detector flag through its root"
                );
                assert!(
                    !input
                        .actors
                        .iter()
                        .any(|actor| actor.id == 1 && actor.subscribed),
                    "the root carries no subscription of its own here"
                );
                assert!(send_names(output, 3, 5), "the detector linkset is told");
                assert!(
                    !output.sends.iter().any(|send| send.prim == 5),
                    "the part it passed through is not told"
                );
                assert!(
                    !output.sends.iter().any(|send| send.prim == 1),
                    "an unsubscribed root is not told"
                );
                assert_eq!(score(output, 3), 1);
                assert_eq!(score(output, 5), 1);
                assert_eq!(output.tracked, vec![3]);
            }
            _ => {}
        }
    }

    #[test]
    fn contact_admission_stops_at_the_buffer_cap() {
        let _guard = limits_lock();
        let before = limit_hits();
        let mut replay = ActorSets::new();
        let first = replay.dispatch(&FrameInput {
            time: 0.0,
            merge_substeps: false,
            overflow: false,
            capacity: 2,
            actors: vec![actor(1), actor(2), actor(3), actor(4)],
            contacts: vec![persist(1, 2), persist(3, 4), persist(1, 3)],
        });
        assert_eq!(limit_hits(), before + 2);
        assert!(first.sends.iter().all(|send| !send.colliders.is_empty()));
        assert_eq!(first.tracked, vec![1, 2]);
        assert_eq!(first.scores.len(), 2);

        let second = replay.dispatch(&FrameInput {
            time: 1.0,
            merge_substeps: false,
            overflow: true,
            capacity: 2,
            actors: vec![actor(5), actor(6), actor(7), actor(8)],
            contacts: vec![persist(5, 6), persist(7, 8), persist(5, 7)],
        });
        assert_eq!(limit_hits(), before + 5);
        assert!(second.sends.iter().all(|send| !send.colliders.is_empty()));
        assert_eq!(second.tracked, vec![1, 2]);
    }

    #[test]
    fn repeat_timestamps_follow_the_retained_ids() {
        let _guard = limits_lock();
        let mut replay = ActorSets::new();
        let settled = replay.dispatch(&FrameInput {
            time: 0.0,
            merge_substeps: false,
            overflow: false,
            capacity: 2,
            actors: vec![actor(1), actor(2)],
            contacts: vec![persist(1, 2)],
        });
        assert_eq!(settled.tracked, vec![1, 2]);
        assert_eq!(replay.last_sent.len(), 2);

        for (step, base) in [(1.0, 3u32), (2.0, 7u32), (3.0, 11u32)] {
            let _ = replay.dispatch(&FrameInput {
                time: step,
                merge_substeps: false,
                overflow: true,
                capacity: 2,
                actors: vec![
                    actor(base),
                    actor(base + 1),
                    actor(base + 2),
                    actor(base + 3),
                ],
                contacts: vec![persist(base, base + 1)],
            });
            assert_eq!(
                replay.collided_last.iter().copied().collect::<Vec<_>>(),
                vec![1, 2]
            );
            assert!(
                replay.last_sent.len() <= 2,
                "step {step} kept {} timestamps",
                replay.last_sent.len()
            );
            assert!(
                replay
                    .last_sent
                    .keys()
                    .all(|id| replay.collided_last.contains(id))
            );
            assert!(!replay.last_sent.contains_key(&base));
            assert!(!replay.last_sent.contains_key(&(base + 1)));
        }

        let recovered = replay.dispatch(&FrameInput {
            time: 4.0,
            merge_substeps: false,
            overflow: false,
            capacity: 2,
            actors: vec![actor(11), actor(12)],
            contacts: vec![persist(11, 12)],
        });
        assert_eq!(recovered.tracked, vec![11, 12]);
        let stamps: Vec<u32> = replay.last_sent.keys().copied().collect();
        assert_eq!(stamps, vec![11, 12]);
    }

    fn actor(id: u32) -> Actor {
        Actor {
            id,
            subscribed: true,
            physical: true,
            awake: true,
            volume_detect: false,
            avatar: false,
        }
    }

    /// A subscribed character, which `_frameAvatars` resolves and `_framePrims`
    /// does not (`JoltScene.cs` 3285-3293 at Pin9), so it is told through the
    /// avatar's door. Not physical, as the engine's character is.
    fn avatar(id: u32) -> Actor {
        Actor {
            id,
            subscribed: true,
            physical: false,
            awake: true,
            volume_detect: false,
            avatar: true,
        }
    }

    /// One of the avatar's own contacts. The backend reports the character as
    /// side A with no body and the touched body as side B
    /// (`JoltScene.cs` 3351-3353 at Pin9), so the avatar is the recipient and
    /// names the body, and its feet flag is the report's own strict test on the
    /// normal's Z (3353) rather than the prim constructor's true.
    fn avatar_contact(avatar: u32, body: u32, z: f32, speed: f32) -> ContactReport {
        ContactReport {
            phase: ContactPhase::Persist,
            child_a: avatar,
            user_a: avatar,
            child_b: body,
            user_b: body,
            body_a: false,
            body_b: true,
            point: [1.0, 0.0, z],
            normal: [0.0, 0.0, -1.0],
            relative_speed: speed,
        }
    }

    fn persist(a: u32, b: u32) -> ContactReport {
        ContactReport {
            phase: ContactPhase::Persist,
            child_a: a,
            user_a: a,
            child_b: b,
            user_b: b,
            body_a: true,
            body_b: true,
            point: [1.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            relative_speed: 0.5,
        }
    }

    fn limit_hits() -> u64 {
        let needle =
            "ferroan_limit_hits_total{limit=\"physics.contacts\",action=\"drop\"} ".to_string();
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// The crate's shared limit lock: this module's `physics.contacts` drop
    /// id is counted by the contact-log and scene-ring tests in `native.rs`,
    /// and their deltas are exact only while one lock serializes all three.
    fn limits_lock() -> std::sync::MutexGuard<'static, ()> {
        crate::terrain::test_refusal_lock()
    }

    fn score(output: &FrameOutput, id: u32) -> i32 {
        output
            .scores
            .iter()
            .find(|(actor, _)| *actor == id)
            .expect("score")
            .1
    }

    fn send_speed(output: &FrameOutput, prim: u32, collider: u32) -> u32 {
        let send = output
            .sends
            .iter()
            .find(|send| send.prim == prim)
            .expect("send");
        let (_, contact) = send
            .colliders
            .iter()
            .find(|(id, _)| *id == collider)
            .expect("collider");
        contact.relative_speed.to_bits()
    }

    /// The surface normal one delivered collider carries, as float bits.
    fn normal_bits(output: &FrameOutput, prim: u32, collider: u32) -> [u32; 3] {
        let send = output
            .sends
            .iter()
            .find(|send| send.prim == prim)
            .expect("send");
        let (_, contact) = send
            .colliders
            .iter()
            .find(|(id, _)| *id == collider)
            .expect("collider");
        [
            contact.normal[0].to_bits(),
            contact.normal[1].to_bits(),
            contact.normal[2].to_bits(),
        ]
    }

    fn send_names(output: &FrameOutput, prim: u32, collider: u32) -> bool {
        output
            .sends
            .iter()
            .any(|send| send.prim == prim && send.colliders.iter().any(|(id, _)| *id == collider))
    }

    fn send_empty(output: &FrameOutput, prim: u32) -> bool {
        output
            .sends
            .iter()
            .any(|send| send.prim == prim && send.colliders.is_empty())
    }

    fn current_names(output: &FrameOutput, prim: u32, collider: u32) -> bool {
        output
            .current
            .iter()
            .any(|set| set.prim == prim && set.colliders.iter().any(|(id, _)| *id == collider))
    }

    fn parse_frame(text: &str, capacity: usize) -> FrameInput {
        let mut time = 0.0f64;
        let mut merge_substeps = false;
        let mut overflow = false;
        let mut actors = Vec::new();
        let mut contacts = Vec::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("time ") {
                time = f64::from_bits(u64::from_str_radix(rest, 16).expect("time"));
            } else if let Some(rest) = line.strip_prefix("merge ") {
                merge_substeps = rest == "1";
            } else if let Some(rest) = line.strip_prefix("overflow ") {
                overflow = rest == "1";
            } else if let Some(rest) = line.strip_prefix("actor ") {
                let mut words = rest.split(' ');
                actors.push(Actor {
                    id: words.next().expect("id").parse().expect("actor"),
                    subscribed: words.next().expect("subscribed") == "1",
                    physical: words.next().expect("physical") == "1",
                    awake: words.next().expect("awake") == "1",
                    volume_detect: words.next().expect("volume detect") == "1",
                    avatar: words.next().expect("avatar") == "1",
                });
            } else if let Some(rest) = line.strip_prefix("contact ") {
                contacts.push(parse_contact(rest));
            }
        }
        FrameInput {
            time,
            merge_substeps,
            overflow,
            capacity,
            actors,
            contacts,
        }
    }

    fn parse_contact(rest: &str) -> ContactReport {
        let mut words = rest.split(' ');
        let phase = match words.next().expect("phase") {
            "begin" => ContactPhase::Begin,
            "persist" => ContactPhase::Persist,
            "end" => ContactPhase::End,
            other => panic!("phase {other}"),
        };
        let id =
            |words: &mut std::str::Split<'_, char>| words.next().expect("id").parse().expect("id");
        let child_a = id(&mut words);
        let user_a = id(&mut words);
        let child_b = id(&mut words);
        let user_b = id(&mut words);
        let body_a = words.next().expect("body a") == "1";
        let body_b = words.next().expect("body b") == "1";
        let bits = |words: &mut std::str::Split<'_, char>| {
            f32::from_bits(u32::from_str_radix(words.next().expect("bits"), 16).expect("float"))
        };
        ContactReport {
            phase,
            child_a,
            user_a,
            child_b,
            user_b,
            body_a,
            body_b,
            point: [bits(&mut words), bits(&mut words), bits(&mut words)],
            normal: [bits(&mut words), bits(&mut words), bits(&mut words)],
            relative_speed: bits(&mut words),
        }
    }

    fn output_section(frame_text: &str) -> String {
        let mut out = String::new();
        let mut started = false;
        for line in frame_text.lines() {
            if line.starts_with("phase ") || line.starts_with("send ") || line.starts_with("score ")
            {
                started = true;
            }
            if started && !line.is_empty() {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }

    fn format_output(output: &FrameOutput) -> String {
        let mut text = String::new();
        text.push_str("phase current\n");
        for send in output
            .sends
            .iter()
            .filter(|send| !send.colliders.is_empty())
        {
            text.push_str(&format!("send {}\n", send.prim));
            for (id, contact) in &send.colliders {
                write_contact(&mut text, "sent", *id, contact);
            }
        }
        text.push_str("phase end\n");
        for send in output.sends.iter().filter(|send| send.colliders.is_empty()) {
            text.push_str(&format!("send {} empty\n", send.prim));
        }
        for (id, score) in &output.scores {
            text.push_str(&format!("score {id} {score}\n"));
        }
        text.push_str("tracked");
        for id in &output.tracked {
            text.push(' ');
            text.push_str(&id.to_string());
        }
        text.push('\n');
        for (id, score) in &output.top {
            text.push_str(&format!("top {id} {score}\n"));
        }
        for set in &output.current {
            text.push_str(&format!("current {}\n", set.prim));
            for (id, contact) in &set.colliders {
                write_contact(&mut text, "held", *id, contact);
            }
        }
        for (id, plane) in &output.planes {
            text.push_str(&format!("plane {id}"));
            for value in plane {
                text.push(' ');
                text.push_str(&format!("{:08X}", value.to_bits()));
            }
            text.push('\n');
        }
        text
    }

    fn write_contact(text: &mut String, label: &str, id: u32, contact: &super::KeptContact) {
        text.push_str(label);
        text.push(' ');
        text.push_str(&id.to_string());
        for value in contact
            .position
            .iter()
            .chain(contact.normal.iter())
            .chain(std::iter::once(&contact.relative_speed))
        {
            text.push(' ');
            text.push_str(&format!("{:08X}", value.to_bits()));
        }
        text.push(' ');
        text.push_str(if contact.feet { "1" } else { "0" });
        text.push('\n');
    }

    fn value<'a>(text: &'a str, prefix: &str) -> &'a str {
        text.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .expect("prefix")
    }

    /// F107: 4096 stored bytes. The harness read a contact count of
    /// 1,160,192,605 at offset 25 and pushed that many 48-byte reports from
    /// fixed offsets into its own vector before calling `dispatch`; the
    /// first allocation that does not fit is 2^27 × 48 = 6,442,450,944
    /// bytes, the size the finding reported. `dispatch` allocates with the
    /// admitted actors and contacts, never with `capacity`, and a production
    /// frame comes from the Jolt contact buffer `physics.contacts` bounds.
    /// No packet, HTTP body, LLSD value, database row, archive,
    /// configuration file or script call reaches this module yet.
    #[test]
    fn f107_collision_dispatch() {
        let bytes = include_bytes!("../tests/findings/F107.bin");
        assert_eq!(bytes.len(), 4096);
        let contact_count = u32::from_le_bytes(bytes[25..29].try_into().unwrap());
        assert_eq!(contact_count, 1_160_192_605);
        assert_eq!(std::mem::size_of::<ContactReport>(), 48);
        assert_eq!(
            (1usize << 27) * std::mem::size_of::<ContactReport>(),
            6_442_450_944
        );
        // The decoded cap is 649 and the frame holds one actor and one
        // contact. A capacity past every `usize` admits the same small
        // frame: the output follows the frame, not the cap.
        let capacity = u32::from_le_bytes(bytes[10..14].try_into().unwrap());
        assert_eq!(capacity, 649);
        let actor = Actor {
            id: 1,
            subscribed: true,
            physical: true,
            awake: true,
            volume_detect: false,
            avatar: false,
        };
        for cap in [capacity as usize, usize::MAX] {
            let frame = FrameInput {
                time: 1.0,
                merge_substeps: false,
                overflow: false,
                capacity: cap,
                actors: vec![actor],
                contacts: vec![ContactReport {
                    phase: ContactPhase::Begin,
                    child_a: 1,
                    user_a: 2,
                    child_b: 2,
                    user_b: 1,
                    body_a: true,
                    body_b: true,
                    point: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    relative_speed: 0.5,
                }],
            };
            let mut sets = ActorSets::new();
            let output = sets.dispatch(&frame);
            assert_eq!(output.sends.len(), 1, "cap {cap}");
            assert_eq!(output.sends[0].prim, 1, "cap {cap}");
            assert_eq!(output.sends[0].colliders.len(), 1, "cap {cap}");
            assert_eq!(output.scores.len(), 1, "cap {cap}");
        }
    }
}
