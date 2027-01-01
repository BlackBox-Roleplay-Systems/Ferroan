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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q497's position and rotation bindings: the world, local and
//! region reads and writes of a part's position and rotation.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── The Q497 position and rotation bindings ────────────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 1963-2033 and 2211-2254 at Pin10
    // 7dbaf74dd6, and the part pose they read and write is the stored scene's
    // own (`StoredScene::part_pose`). A gone or hidden part answers the pin's
    // null host as every scene read and write does (Q432c): a read answers
    // `<0, 0, 0>` or the identity, a write runs nothing. One gap the row's
    // recording cannot carry is recorded in docs/found/Q497.md: the attachment
    // and past-the-edge branches — the wearer's pose and the synchronous grid
    // lookup the frame does not carry, both belonging to rows outside this one.
    // The pin's `ScriptSleep(200)` after the three pose writes was booked to
    // P4.23 (Q275) and is carried now, as [`MOVE_SLEEP_MS`].

    /// `llGetPos` (Q497): `m_host == null ? Vector3.Zero :
    /// SlCompatiblePosition(m_host)` (`LSLSystemAPI.cs` 1963).
    /// SlCompatiblePosition (1973-1980) answers the part's `AbsolutePosition` —
    /// a root's region position, a child's group position plus its offset
    /// turned by the root's rotation — except for a child of an attachment,
    /// which answers its offset turned by the wearer's rotation plus the
    /// wearer's position. The gone and hidden parts answer the null host's
    /// `<0, 0, 0>`; an attached group answers the null-wearer fallback
    /// `AbsolutePosition` (docs/found/Q497.md).
    pub(super) fn scene_get_pos(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return zero;
        };
        SceneAnswer::Value(SceneValue::Vector(pose.world_position))
    }

    /// `llGetLocalPos` (Q497): `m_host == null ? Vector3.Zero :
    /// PartLocalPos(m_host)` (`LSLSystemAPI.cs` 1983). PartLocalPos (7606-7611)
    /// answers a root's region position — an attachment's, its `AttachedPos` —
    /// and a child's `OffsetPosition`, the offset from the root. The same read
    /// as PRIM_POS_LOCAL. The gone and hidden parts answer the null host's
    /// `<0, 0, 0>`.
    pub(super) fn scene_get_local_pos(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return zero;
        };
        SceneAnswer::Value(SceneValue::Vector(pose.local_position))
    }

    /// `llGetRot` (Q497): `m_host == null ? Quaternion.Identity :
    /// PartRegionRot(m_host)` (`LSLSystemAPI.cs` 1995). PartRegionRot
    /// (7621-7634) answers the part's region rotation: on an attachment's root,
    /// the wearer's rotation — the camera's in mouselook — and otherwise
    /// `GetWorldRotation`, a child's the root's times its own. The same read as
    /// PRIM_ROTATION. The gone and hidden parts answer the null host's
    /// identity; an attached root answers the null-wearer fallback
    /// `GroupRotation`, the root's own rotation (docs/found/Q497.md).
    pub(super) fn scene_get_rot(&self, call: &SceneCall) -> SceneAnswer {
        let identity = SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return identity;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return identity;
        };
        SceneAnswer::Value(SceneValue::Rotation(pose.world_rotation))
    }

    /// `llGetLocalRot` (Q497): `m_host?.RotationOffset ?? Quaternion.Identity`
    /// (`LSLSystemAPI.cs` 1996). The part's local rotation, a child's relative
    /// to the root and a root's its own region rotation. The gone and hidden
    /// parts answer the null host's identity.
    pub(super) fn scene_get_local_rot(&self, call: &SceneCall) -> SceneAnswer {
        let identity = SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return identity;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return identity;
        };
        SceneAnswer::Value(SceneValue::Rotation(pose.local_rotation))
    }

    /// `llGetRootPosition` (Q497): `m_host?.ParentGroup?.AbsolutePosition ??
    /// Vector3.Zero` (`LSLSystemAPI.cs` 1984). The group's region position —
    /// the root's `GroupPosition` — whichever part the script belongs to. The
    /// gone and hidden parts answer the null host's `<0, 0, 0>`.
    pub(super) fn scene_get_root_position(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return zero;
        };
        SceneAnswer::Value(SceneValue::Vector(pose.root_position))
    }

    /// `llGetRootRotation` (Q497): the root's `PartRegionRot`
    /// (`LSLSystemAPI.cs` 1999-2000): on an attachment's root, the wearer's
    /// rotation, and otherwise the root's `GetWorldRotation`, so it matches
    /// `llGetRot` on the root. The gone and hidden parts answer the null host's
    /// identity; the attached root's wearer branch is the gap `llGetRot`
    /// records (docs/found/Q497.md).
    pub(super) fn scene_get_root_rotation(&self, call: &SceneCall) -> SceneAnswer {
        let identity = SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return identity;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return identity;
        };
        SceneAnswer::Value(SceneValue::Rotation(pose.root_rotation))
    }

    /// `llSetPos` (Q497): the pin's body (`LSLSystemAPI.cs` 1988-1993) returns
    /// on the null host, runs `SetPrimLocalPos` (7583-7600) and then
    /// `ScriptSleep(200)`. SetPrimLocalPos is the helper PRIM_POSITION uses: an
    /// unattached root takes a region position capped to 10 m from where it is,
    /// an attachment's root its offset from the attach point capped to 3.5 m, a
    /// child its offset from the root capped to 256 m (54 m on an attachment),
    /// and a longer move stops at the cap along the same line. The root moves
    /// the object through `UpdateGroupPosition`, whose `AbsolutePosition` setter
    /// crosses an object whose position leaves the region; a child takes the
    /// vector as its offset (`UpdateOffSet`). The frame applies it through the
    /// stored scene's own change path (D39) and offers the viewers with this
    /// frame's next offer.
    ///
    /// An object in transit takes no move (`SetPrimLocalPos` returns, 7586). A
    /// move the cap leaves past the region edge is refused by the
    /// `AbsolutePosition` setter's crossing, which this `&self` path does not
    /// start — the object stays and the viewers get the snap-back, the gap
    /// docs/found/Q497.md records; the row's recording keeps every move inside
    /// the region. An attachment's root takes no move either, until the attach
    /// rows (P2.13c) land: the pin's `UpdateGroupPosition`
    /// (`SceneObjectGroup.cs` 5861-5863) writes that capped vector to the
    /// root's `AttachedPos` and not to the group position, and the
    /// `AttachedPos` write target is the attach row's — applying it through
    /// the group-position change would write an attach-point offset as the
    /// group's region position. Production holds no attachments, the attach
    /// writer being test-only, and a child of an attachment still takes its
    /// move: the pin routes a child through `UpdateOffSet` whatever the group
    /// is (7594-7597), the offset write this handler already makes.
    pub(super) fn scene_set_pos(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return gone;
        };
        let Some([tx, ty, tz]) = call.args.vectors.first().copied() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its vector is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("llSetPos arrived without its vector".into());
        };
        if self.objects.in_transit(local_id) {
            // 7586: an object in transit takes no move, and the sleep at 1992
            // is outside `SetPrimLocalPos`, so the call still leaves one.
            return moved();
        }
        // The attachment root's write target is the root's `AttachedPos`
        // (`SceneObjectGroup.cs` 5861-5863), which the attach rows (P2.13c)
        // own and the change path does not carry: the call answers the pin's
        // void and writes nothing here (docs/found/Q497.md). The pin's sleep
        // is outside `SetPrimLocalPos` (1992), so this branch leaves the script
        // asleep for it as the move does.
        if pose.is_root && pose.attachment {
            return moved();
        }
        // The anchor and the cap (7588-7590): an unattached root moves from
        // where it is at most 10 m. A child's target is the offset the pin
        // stores through `UpdateOffSet` (7597), so the pin anchors the
        // child's cap at `Vector3.Zero` — the origin of the root's frame —
        // and the cap is the offset's length: 256 m from the root, 54 m on
        // an attachment, not a region-space distance from the root's
        // position. A longer move stops at the cap along the same line.
        let (anchor, limit) = if pose.is_root {
            (pose.world_position, 10.0)
        } else if pose.attachment {
            ([0.0; 3], 54.0)
        } else {
            ([0.0; 3], 256.0)
        };
        let target = cap_move([tx, ty, tz], anchor, limit);
        let applied = if pose.is_root {
            // `UpdateGroupPosition`: the group position, the
            // `AbsolutePosition` setter's crossing and the group terse update.
            // The entry gate the viewer's group move rides (`CanObjectEntry`,
            // `SceneObjectGroup.cs` 6121) does not apply to a script's own
            // move — the pin reaches `UpdateGroupPosition` through `SetPrimLocalPos` (1991, 7594) — so
            // the change carries it.
            self.objects.apply_change(
                local_id,
                object_change::Change {
                    kind: object_change::GROUP | object_change::POSITION,
                    position: target,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [0.0; 3],
                },
                object_change::EditDecision {
                    can_edit: true,
                    can_move: false,
                    can_entry: true,
                },
            )
        } else {
            // `UpdateOffSet`: the child's offset from the root.
            self.objects.apply_change(
                local_id,
                object_change::Change {
                    kind: object_change::POSITION,
                    position: target,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [0.0; 3],
                },
                object_change::EditDecision {
                    can_edit: true,
                    can_move: false,
                    can_entry: false,
                },
            )
        };
        self.offer_edit(&applied.offers);
        moved()
    }

    /// `llSetRot` (Q497): the pin's body (`LSLSystemAPI.cs` 2006-2018) returns
    /// on the null host or a deleted group, leaves an object in transit alone,
    /// normalises the rotation (`NormalizedRot`, 2028-2032) and then — SL: "If
    /// the prim is not the root prim it is offset by the root's rotation" —
    /// sets the root's rotation (`UpdateGroupRotationR`) or, on a child, the
    /// root's rotation times the one given; `ScriptSleep(200)` follows either
    /// way (docs/found/Q497.md).
    ///
    /// What a part's `RotationOffset` reads back is not what the setter's
    /// `Normalize` leaves in `m_rotationOffset` on a root. The recording
    /// (`fixtures/script-oracle/position.txt`, the pin's own engine) settles it:
    /// the root section's `root-rot after` for `llSetRot(<0, 0, 2, 2>)` is
    /// `NormalizedRot`'s output `0 0 0.70710677 0.70710677` (0x3F3504F3), while
    /// the linkset child's `child-rot after` is the normalised product
    /// `0 0 0.7071068 -0.7071068` (0x3F3504F4). The root's `RotationOffset`
    /// getter (`SceneObjectPart.cs` 1000-1010) returns the physics actor's
    /// `Orientation` for a root (`_parentID == 0`) with an actor, and the
    /// setter (1012-1042) assigns that actor the written `value` while it
    /// normalises the separate `m_rotationOffset` field — so a root reads back
    /// the value written, `NormalizedRot`'s output, without the setter's second
    /// normalise, and a child reads back the normalised `m_rotationOffset`. The
    /// getter's actor branch fires only for a root (`_parentID == 0`) whose
    /// `PhysActor` is non-null, so a root with no actor — a drive against the
    /// real `SceneObjectPart` outside a scene gives one of those, as does every
    /// child, whose `_parentID != 0` skips the branch — reads the normalised
    /// 0x3F3504F4. The recording's root reads 0x3F3504F3, which only
    /// `actor.Orientation` answers, so the in-scene root carries a `PhysActor`
    /// and the non-physical root section reads 0x3F3504F3 too; Position.cs's
    /// "no actor is made" note is about `UsesPhysics` reading a post-insertion
    /// `PrimFlags.Physics` alone for `llSetRegionPos`, not this property. The
    /// recording is the in-scene observable and is what the frame stores
    /// (docs/found/Q497.md). The frame applies it through the stored scene's own
    /// change path (D39).
    pub(super) fn scene_set_rot(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return gone;
        };
        let Some([x, y, z, w]) = call.args.rotations.first().copied() else {
            return SceneAnswer::Failed("llSetRot arrived without its rotation".into());
        };
        if self.objects.in_transit(local_id) {
            // 2011: an object in transit keeps its rotation; the sleep at 2017
            // is outside that test, so the call still leaves it.
            return moved();
        }
        let rot = normalized_rot([x, y, z, w]);
        let (kind, rotation) = if pose.is_root {
            // `UpdateGroupRotationR`: the root reads back the value written,
            // `NormalizedRot`'s output, not the setter's re-normalised field
            // (the recording's `root-rot after`), the children's local rotations
            // unchanged (their world rotations follow the root).
            (object_change::GROUP | object_change::ROTATION, rot)
        } else {
            // The root's rotation times the one given, then the setter's
            // normalise the child reads back.
            (
                object_change::ROTATION,
                pin_normalize(crate::obb::quat_mul(pose.root_rotation, rot)),
            )
        };
        let applied = self.objects.apply_change(
            local_id,
            object_change::Change {
                kind,
                position: [0.0; 3],
                rotation,
                scale: [0.0; 3],
            },
            object_change::EditDecision {
                can_edit: true,
                can_move: false,
                can_entry: false,
            },
        );
        self.offer_edit(&applied.offers);
        moved()
    }

    /// `llSetLocalRot` (Q497): the pin's body (`LSLSystemAPI.cs` 2020-2025)
    /// returns on the null host, sets the part's local rotation to the
    /// normalised one (`NormalizedRot`) and `ScriptSleep(200)` follows
    /// (docs/found/Q497.md). It carries no in-transit gate of its own —
    /// `UpdateRotation` runs on any part — and on a child sets the
    /// `RotationOffset` directly, where `llSetRot` offsets it by the root's; on
    /// the root it is the *identical* write `llSetRot` makes
    /// (`UpdateRotation(NormalizedRot(input))` on the root part, `m_host` being
    /// the root), so it reads back the same value the recording fixes for the
    /// root (`scene_set_rot`'s comment): `NormalizedRot`'s output, not the
    /// setter's re-normalised field. A child reads back the setter's normalise
    /// of what was written. The recording does not distinguish this root case
    /// on its own — case 14's read is the engine's five-fractional-digit
    /// `(string)` cast, which cannot tell the two forms apart, and the root's
    /// stored value is overwritten by case 15's `llSetRot` before the
    /// bit-exact after-read — so the consistency rests on the two handlers
    /// sharing one write path, which the scene-call test beside the replay now
    /// pins at the recording's own bits: `the_root_local_rot_stores_the_written_normalised_rotation`
    /// drives the root with case 15's `<0, 0, 2, 2>` — the rotation that
    /// tells the two forms apart, one ulp — and compares the stored bits
    /// (docs/found/Q497.md). The frame applies it
    /// through the stored scene's own change path (D39).
    pub(super) fn scene_set_local_rot(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return gone;
        };
        let Some([x, y, z, w]) = call.args.rotations.first().copied() else {
            return SceneAnswer::Failed("llSetLocalRot arrived without its rotation".into());
        };
        let normalized = normalized_rot([x, y, z, w]);
        let rotation = if pose.is_root {
            normalized
        } else {
            pin_normalize(normalized)
        };
        let kind = if pose.is_root {
            object_change::GROUP | object_change::ROTATION
        } else {
            object_change::ROTATION
        };
        let applied = self.objects.apply_change(
            local_id,
            object_change::Change {
                kind,
                position: [0.0; 3],
                rotation,
                scale: [0.0; 3],
            },
            object_change::EditDecision {
                can_edit: true,
                can_move: false,
                can_entry: false,
            },
        );
        self.offer_edit(&applied.offers);
        moved()
    }

    /// `llSetRegionPos` (Q497): the pin's body (`LSLSystemAPI.cs` 2211-2245)
    /// answers FALSE, with the object left where it is, for a deleted group, one
    /// in transit, an avatar attachment, a dynamic (physical) object, a position
    /// more than 10 m outside the region or above 4096 m, a NaN component, an
    /// object-entry refusal, a parcel refusal, and a position past the edge with
    /// no region there (`RegionExistsAt`, 2248-2254); below ground the object
    /// goes to ground level, and the call is FALSE if that is more than 0.1 m
    /// up. Inside the region the object takes core's object-entry check and the
    /// rez check when it changes parcel. The frame applies the move through the
    /// stored scene's own change path (D39) and reads the ground from the
    /// region's heightmap, as `World.GetGroundHeight` reads it.
    ///
    /// `RegionExistsAt` is a synchronous grid lookup
    /// (`World.GridService?.GetRegionByPosition`), and the frame carries no grid
    /// client and no neighbour table: a position past the edge answers FALSE with
    /// the object left in place, the pin's own answer when no region sits there
    /// (its test `PastTheEdgeWithNoRegionThereIsFalseAndDoesNotMove`). The
    /// crossing into a region that does sit past the edge is the gap
    /// docs/found/Q497.md records, and with it the `!inRegion` answer branch at
    /// 2243, unreachable past that refusal.
    pub(super) fn scene_set_region_pos(
        &self,
        call: &SceneCall,
        map: Option<&Heightmap>,
    ) -> SceneAnswer {
        let no = SceneAnswer::Value(SceneValue::Int(0));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return no;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return no;
        };
        let Some([px, py, pz]) = call.args.vectors.first().copied() else {
            return SceneAnswer::Failed("llSetRegionPos arrived without its vector".into());
        };
        // 2213-2215: a deleted group (the gone part above), one in transit, an
        // attachment or a dynamic object answers FALSE and does not move.
        if self.objects.in_transit(local_id) || pose.attachment {
            return no;
        }
        let Some(physical) = self.objects.root_uses_physics(local_id) else {
            return no;
        };
        if physical {
            return no;
        }
        // 2217-2220: more than 10 m outside the region, above 4096 m, or a NaN
        // component answers FALSE and does not move.
        let size_x = REGION_SIZE[0] as f32;
        let size_y = REGION_SIZE[1] as f32;
        if px < -10.0
            || px > size_x + 10.0
            || py < -10.0
            || py > size_y + 10.0
            || pz > 4096.0
            || px.is_nan()
            || py.is_nan()
            || pz.is_nan()
        {
            return no;
        }
        // 2222-2225: inside the region or not, the ground under the clamped
        // point, and below ground the object goes to ground level.
        let in_region = px >= 0.0 && px < size_x && py >= 0.0 && py < size_y;
        let ground = map
            .map(|map| map.height_at(px.clamp(0.0, size_x - 0.01), py.clamp(0.0, size_y - 0.01)))
            .unwrap_or(0.0);
        let deep_below_ground = pz < ground - 0.1;
        let z = if pz < ground { ground } else { pz };
        let position = [px, py, z];
        if in_region {
            // 2229-2234: core's object-entry check, then the rez check when the
            // move changes parcel. The pin passes `false` here — a group moved
            // inside its region did not enter one, so the same-parcel
            // exemption runs (Q78's third argument).
            if !self.can_object_entry(local_id, position, false) {
                return no;
            }
            if let Some(parcels) = &self.parcels {
                let here = parcels.at_metres(pose.root_position[0], pose.root_position[1]);
                let there = parcels.at_metres(position[0], position[1]);
                if let (Some(here), Some(there)) = (here, there)
                    && here.id != there.id
                    && !self.can_rez_at(pose.owner_id, position)
                {
                    return no;
                }
            }
        } else {
            // 2236-2239: past the edge, the grid must have a region there. The
            // frame carries no grid lookup, so this is the pin's no-region
            // answer (docs/found/Q497.md).
            return no;
        }
        // 2241: `UpdateGroupPosition` — the group position, the entry gate the
        // check above already ran, so the change carries it.
        let applied = self.objects.apply_change(
            local_id,
            object_change::Change {
                kind: object_change::GROUP | object_change::POSITION,
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [0.0; 3],
            },
            object_change::EditDecision {
                can_edit: true,
                can_move: false,
                can_entry: true,
            },
        );
        self.offer_edit(&applied.offers);
        // 2242-2244: below ground the move happened but the call is FALSE
        // (2242); the `!inRegion` branch (2243) is unreachable past the
        // refusal above; inside the region the answer is the pin's own landing
        // tolerance (2244), `DistanceSquared(...) <= 0.01f` — TRUE when the
        // object came to rest within 0.1 m of the point, read from the
        // position the move left.
        if deep_below_ground {
            return no;
        }
        let landed = self.objects.part_pose(local_id);
        let rest = landed.map(|pose| pose.root_position).unwrap_or(position);
        let dx = rest[0] - position[0];
        let dy = rest[1] - position[1];
        let dz = rest[2] - position[2];
        let distance_squared = dx * dx + dy * dy + dz * dz;
        SceneAnswer::Value(SceneValue::Int(i32::from(distance_squared <= 0.01)))
    }
}

/// The answer the pin's three pose writes give: the void they return, with the
/// `ScriptSleep(200)` each runs after its write sitting behind it
/// (`LSLSystemAPI.cs` 1992, 2017 and 2024 at Pin10). The sleep is outside
/// every branch inside the write — an object in transit, an attachment's root,
/// a capped move — so a call that got past the pin's null host (and, for
/// `llSetRot`, its null or deleted group) answers this whether or not the part
/// moved. The null-host answers do not: those return before the sleep.
///
/// Below the block and reached by its full path rather than by an import at the
/// head: the module keeps `use super::*;` beside its `impl Scene`, which
/// `frame_split`'s guard on the shipped rows reads, and the split left no line
/// between the two for an import to sit in.
fn moved() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Void,
        sleep_ms: crate::sleeps::MOVE_SLEEP_MS,
        shout: None,
    }
}
