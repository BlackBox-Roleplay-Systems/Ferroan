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
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/Defaults.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/ScriptBase/LSL_Constants.cs
//   Source/InWorldz.Phlox/Types/Defaults.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q479's sit-target row (P4.G9.5, "Sit targets and unsit from scripts"): the
//! six LSL functions `llSitTarget`, `llLinkSitTarget`, `llAvatarOnSitTarget`,
//! `llAvatarOnLinkSitTarget`, `llUnSit` and `llSitOnLink`, their handler bodies
//! and the value rules they share.
//!
//! The reference is `LSLSystemAPI.cs` at Pin10 `7dbaf74dd6`
//! (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`): `llSitTarget` 4038-4042,
//! `PrimSetSitTarget` 4058-4068 (with the comment at 4044-4057),
//! `llAvatarOnSitTarget` 4069-4074, `llUnSit` 4075-4095, `llLinkSitTarget`
//! 4096-4101, `llAvatarOnLinkSitTarget` 4103-4112, `llSitOnLink` 21196-21252,
//! `NormalizedRot` 2028-2032, `HasParcelPowers` 11149-11164,
//! `HasExperiencePermission` 21829-21844 and `GetScriptExperienceId`
//! 21814-21823, with `PhloxExperienceAdapter.GetScriptExperience` 230-237 of
//! `PhloxExperienceAdapter.cs` beside them. The engine declarations are
//! `builtins.txt` 17, 18, 263, 477, 478 and 513 of secondlife/slua
//! `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1`.
//!
//! Sitting itself is not here. The sit, the stand and the occupancy are Q198
//! (`SendSitResponse`/`seat_avatar`, the `HandleAgentSit` body), Q199a
//! (`PhysicsSit`) and Q199b (`stand_up_presence`, the stand pose); this row
//! binds to those and opens no second one. The occupancy a sit records is
//! [`Scene::sit_claims`], the pin's `SitTargetAvatar`
//! (`SceneObjectPart.cs` 1619, written by `AddSittingAvatar` 5867-5868 and
//! cleared by `RemoveSittingAvatar` 5892-5901), and the seat an avatar holds is
//! the presence's own, which both of the pin's sit pipelines write:
//! `Avatar::seat` first and
//! [`Body::sitting_on`](crate::motion::Body::sitting_on) after it (the pin's
//! `IsSatOnObject`/`ParentID`). [`Scene::scene_un_sit`] stands through the
//! region's own door for whichever of the two holds the seat,
//! [`Scene::clear_seat`] for the viewer's record and
//! [`Scene::stand_up_presence`] for the body one, and nothing else stands
//! anyone.
//!
//! The sit-target value rules are [`Self::sit_target_edit`]: an active target
//! holds the offset to SL's [-300, 300] m on each axis and a unit rotation, an
//! inactive one is the zero offset with the identity rotation, and the active
//! flag is the offset's inequality with the zero vector (`PrimSetSitTarget`
//! 4058-4068, the ll functions passing `offset != Vector3.Zero`). One divergence
//! the row does not carry: the pin's comment at 4044-4057 records that the
//! region stores do not save the sit-target state, so after a region restart
//! such a target is off. Whether Ferroan's store keeps
//! [`ObjectPart::sit_target_active`](crate::stored_scene) across a restart is
//! recorded under this item rather than assumed either way.

use super::*;

impl Scene {
    /// `llSitTarget` (`LSLSystemAPI.cs` 4038-4042): set the sit target on the
    /// script's own part. A null host returns; otherwise
    /// `PrimSetSitTarget(m_host, offset != Vector3.Zero, offset, rot)`. The pin
    /// addresses `m_host` itself, not a link selection, so the edit lands on the
    /// one host part and [`Self::scene_link_sit_target`] is the row's only loop.
    pub(super) fn scene_sit_target(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(&offset) = call.args.vectors.first() else {
            return SceneAnswer::Failed("llSitTarget arrived without its offset".into());
        };
        let Some(&rotation) = call.args.rotations.first() else {
            return SceneAnswer::Failed("llSitTarget arrived without its rotation".into());
        };
        let effect = self
            .objects
            .apply_script_field(host, &Self::sit_target_edit(offset, rotation));
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llLinkSitTarget` (`LSLSystemAPI.cs` 4096-4101): set the sit target on
    /// every part `GetLinkParts(link)` selects. A null host returns before the
    /// selection is read; an empty selection runs nothing, which is the pin's
    /// own answer for a link number no part carries.
    pub(super) fn scene_link_sit_target(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llLinkSitTarget arrived without its link number".into());
        };
        let Some(&offset) = call.args.vectors.first() else {
            return SceneAnswer::Failed("llLinkSitTarget arrived without its offset".into());
        };
        let Some(&rotation) = call.args.rotations.first() else {
            return SceneAnswer::Failed("llLinkSitTarget arrived without its rotation".into());
        };
        let edit = Self::sit_target_edit(offset, rotation);
        for &local_id in &self.objects.link_parts(host, link) {
            let effect = self.objects.apply_script_field(local_id, &edit);
            self.offer_script_effect(&effect);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llAvatarOnSitTarget` (`LSLSystemAPI.cs` 4069-4074): the key of the agent
    /// seated on the host part, the zero key when nobody is. The pin reads
    /// `m_host.SitTargetAvatar` and answers the zero key for the zero value;
    /// [`Scene::sit_claims`] is that record. A claim is read as an avatar on the
    /// target only while the agent it names is a presence — the same reading
    /// [`Scene::sit_claim_active`] takes for occupancy, so a claim whose agent
    /// has left answers the zero key here as it leaves the seat free there.
    pub(super) fn scene_avatar_on_sit_target(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Key(Self::zero_key()));
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(part) = self.objects.part_uuid(host) else {
            return gone;
        };
        match self.live_sitter(part) {
            Some(agent) => SceneAnswer::Value(SceneValue::Key(agent.to_string().into_bytes())),
            None => gone,
        }
    }

    /// `llAvatarOnLinkSitTarget` (`LSLSystemAPI.cs` 4103-4112): the key of the
    /// first part `GetLinkParts(linknumber)` selects whose `SitTargetAvatar` is
    /// not the zero key, the zero key when the selection holds no sitter. A null
    /// host answers the zero key before the selection is read.
    pub(super) fn scene_avatar_on_link_sit_target(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Key(Self::zero_key()));
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llAvatarOnLinkSitTarget arrived without its link number".into(),
            );
        };
        for &local_id in &self.objects.link_parts(host, link) {
            if let Some(part) = self.objects.part_uuid(local_id)
                && let Some(agent) = self.live_sitter(part)
            {
                return SceneAnswer::Value(SceneValue::Key(agent.to_string().into_bytes()));
            }
        }
        gone
    }

    /// `llUnSit` (`LSLSystemAPI.cs` 4075-4095): stand the agent the key names
    /// up, when the calling object may. A null host, an empty id, an id that
    /// does not parse, no presence, or a presence not seated on an object
    /// (`ParentID == 0`) all return without standing anyone. Otherwise the avatar
    /// stands when it is seated on this object — the seat part's group is the
    /// host's group — or, failing that, when the host's owner holds parcel
    /// powers over the parcel the avatar sits on
    /// ([`Self::has_parcel_powers`], the pin's `HasParcelPowers` 11149-11164 at
    /// the agent's `AbsolutePosition`, read live at 4091-4092 through
    /// [`Self::seated_land_point`]). There is no owner case: the 4083 comment
    /// records that Halcyon and YEngine have none either, so a refusal is the
    /// pin's silence.
    ///
    /// The pin reads the presence's own `ParentID`, which both of its sit
    /// pipelines write, so the seat is read across both here: the viewer's
    /// `Avatar::seat` first and the NPC door's body seat after it, the read
    /// [`Scene::sitting_roots`] and [`Scene::seated_stand_seat`] make. The stand
    /// then runs through the region's own door for that pipeline, Q199b's —
    /// [`Scene::clear_seat`] releases the viewer's record and
    /// [`Scene::stand_up_presence`] the NPC's, so a stand leaves no seat
    /// reference behind on either. Nothing here stands anyone a third way.
    pub(super) fn scene_un_sit(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(id) = call.args.texts.first() else {
            return gone;
        };
        let Ok(text) = std::str::from_utf8(id) else {
            return gone;
        };
        if text.is_empty() {
            return gone;
        }
        // The pin's `UUID.TryParse` is the grammar [`crate::omv_uuid`] ports; an
        // id it refuses names no presence, which is the same silence the pin's
        // false answer gives, so the parsed id is read straight through.
        let target = crate::omv_uuid(text);
        // The seat and the door that stands it are read together, then the
        // borrow drops before the stand: the pin's `ParentID` is the presence's
        // own, so it is read across both pipelines — the viewer's `Avatar::seat`
        // and the NPC door's `sitting_on()`.
        let seated = self.presences.get(&target).and_then(|avatar| {
            let viewer = avatar.seat.as_ref();
            let seat_root = viewer
                .map(|seat| seat.root_local)
                .or_else(|| avatar.body.sitting_on().map(|seat| seat.group_local_id))?;
            Some((viewer.is_some(), seat_root))
        });
        let Some((viewer, seat_group)) = seated else {
            return gone;
        };
        let Some(host_facts) = self.objects.describe(host) else {
            return gone;
        };
        let stand = if host_facts.root_local_id == seat_group {
            // The seat's group is the host's group: the avatar sits on this
            // object, and the owner is no exception (4082).
            true
        } else {
            // 4091-4092: `sp.AbsolutePosition`, the point the land lookup reads,
            // recomposed from the seat's store on this call and not taken from
            // the pose the sit wrote ([`Self::seated_land_point`]).
            self.seated_land_point(target)
                .is_some_and(|point| self.has_parcel_powers(host_facts.owner_id, point))
        };
        if stand {
            // The door the seat came from: each releases its own record, and the
            // other's would leave the seat reference bound.
            if viewer {
                self.clear_seat(target);
            } else {
                self.stand_up_presence(target);
            }
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llSitOnLink` (`LSLSystemAPI.cs` 21196-21252): force an agent onto a
    /// link's sit target. The pin's codes, in its order: -1 for a null host or
    /// world or an id that does not parse; -3 at 21205-21206
    /// (`XP_ERROR_NOT_EXPERIENCE`) when [`HasExperiencePermission`]
    /// (21829-21844) refuses; -1 for a presence that is not there or is a child
    /// agent; -2 when the agent is already seated;
    /// -1 when no part answers the link; -2 when that part's target is occupied;
    /// else the two-step sit (`HandleAgentRequestSit` then `HandleAgentSit`)
    /// answers 0.
    ///
    /// The experience gate comes before the sit path, and it refuses a script no
    /// experience was ever bound to. `HasExperiencePermission` (21829-21844)
    /// answers false at three points in order — a zero agent (21831), a zero
    /// script experience (21833) and a null adapter (21836) — and the second is
    /// the one that decides it here, so a null adapter is refused at 21833 and
    /// never reaches 21836, and both refusals answer the same -3:
    /// `GetScriptExperienceId` (21814-21823) returns `UUID.Zero` unless the
    /// adapter is present *and* the script's own inventory item carries a
    /// non-zero `ExperienceID`, which `PhloxExperienceAdapter.GetScriptExperience`
    /// (`PhloxExperienceAdapter.cs` 230-237) reads off the item with a Zero
    /// fallback. What is missing here is that seam and not the field: the adapter
    /// is built per call from the region's `IExperienceService` or
    /// `IExperienceModule` (`GetExperienceAdapter` 21799-21805, with
    /// `IsAvailable` at `PhloxExperienceAdapter.cs` 48), and this script host
    /// registers neither, so `GetExperienceModule` is null,
    /// `GetScriptExperienceId` answers Zero at 21822 and the gate refuses at
    /// 21833 — for every script this host can run, with the region's module
    /// present or not. The region side is not what is absent: Ferroan's
    /// `InventoryItem` carries an `experience_id` column
    /// (`crates/ferroan-scene/src/objects.rs`), and the region ports the
    /// experience module's caps
    /// (`crates/ferroan-region/src/experience_caps.rs`), but nothing on this path
    /// reads either, the host having no adapter to read them with. A parseable id
    /// answers -3 and the sit path behind it (the -2, -1 and 0 codes) is
    /// unreachable here; a later row that wires the host to the module reads the
    /// stored id and continues into it, so this row records that rather than
    /// carrying dead branches for it. An id the grammar refuses is distinguished
    /// from the zero key by [`crate::omv_uuid_parsed`]: the refusal is the pin's
    /// -1, the zero key a parseable id the gate refuses at 21831 and answers -3.
    ///
    /// The YEngine side of the pin carries a second `llSitOnLink`,
    /// `LSL_Api.cs` 19214-19269, on SL's `SIT_*` codes (`LSL_Constants.cs`
    /// 1092-1099, with `SIT_OK` 1318): there a script with no experience answers
    /// -1 and a region with no experience module answers 0, not -3. This row
    /// follows the Phlox body — the engine the script oracle runs, which
    /// registers the call at TableIndex 640 (`InWorldz.Phlox/Types/Defaults.cs`
    /// 4524-4530) — and records the other beside it rather than merging the two.
    pub(super) fn scene_sit_on_link(&self, call: &SceneCall) -> SceneAnswer {
        let Some(_host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let Some(id) = call.args.texts.first() else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let Ok(text) = std::str::from_utf8(id) else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        if crate::omv_uuid_parsed(text).is_none() {
            return SceneAnswer::Value(SceneValue::Int(-1));
        }
        // The gate refuses a script no experience was bound to (21833, through
        // GetScriptExperienceId 21814-21823), and every script here is one: the
        // host registers no experience adapter (21799-21805), so the ExperienceID
        // the inventory item stores is never read on this path.
        SceneAnswer::Value(SceneValue::Int(-3))
    }

    /// [`PrimSetSitTarget`](https://wiki.secondlife.com/wiki/LlSitTarget)'s value
    /// rules (`LSLSystemAPI.cs` 4058-4068), as one edit: an active target
    /// (the offset is not the zero vector) holds each offset axis to SL's
    /// [-300, 300] m and a unit rotation, an inactive one is the zero offset with
    /// the identity rotation. The pin reaches this through `SetSitTarget`
    /// (`SceneObjectPart.cs` 211-216), which sets exactly the position, the
    /// orientation and the active flag, so `PRIM_SIT_TARGET` can make a target at
    /// the zero vector active while the ll functions pass the active flag only
    /// for a non-zero offset.
    fn sit_target_edit(offset: [f32; 3], rotation: [f32; 4]) -> ScriptFieldEdit {
        if offset != [0.0; 3] {
            ScriptFieldEdit::SitTarget {
                active: true,
                offset: [
                    clamp_sit_axis(offset[0]),
                    clamp_sit_axis(offset[1]),
                    clamp_sit_axis(offset[2]),
                ],
                rotation: normalized_sit_rotation(rotation),
            }
        } else {
            ScriptFieldEdit::SitTarget {
                active: false,
                offset: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
            }
        }
    }

    /// The agent seated on `part`, when the claim names a presence that is still
    /// here: [`Scene::sit_claims`] is the pin's `SitTargetAvatar`, and a claim
    /// whose agent has left is read as no sitter, the way [`Scene::sit_claim_active`]
    /// reads it for occupancy.
    fn live_sitter(&self, part: Uuid) -> Option<Uuid> {
        self.sit_claims
            .get(&part)
            .copied()
            .filter(|agent| self.presences.contains_key(agent))
    }

    /// `UUID.Zero.ToString()`: the zero key in the lowercase hyphenated "D"
    /// form every key answer in the row uses, the same literal
    /// [`crate::frame::scene_identity_getters`] answers for a null host.
    fn zero_key() -> Vec<u8> {
        Uuid::nil().to_string().into_bytes()
    }

    /// The land point `llUnSit`'s parcel test reads: `sp.AbsolutePosition`
    /// (`LSLSystemAPI.cs` 4091-4092), the seated getter at `ScenePresence.cs`
    /// 786-822 — the seat group's root position plus the seat offset turned by
    /// the root's rotation, recomposed from the store on every call, so a seat
    /// that has moved (`llSetPos`), been turned (`llSetRot`) or been carried by
    /// a vehicle moves the point with it. The sit doors write that getter into
    /// the pose (`frame.rs`'s `seat_avatar` and `physics_sit.rs`), and nothing
    /// writes it again while the avatar sits — the seated body takes no movement
    /// — so the pose is the boarding point and not this.
    ///
    /// A seat the store no longer holds answers `m_pos`, the offset itself
    /// (822's fall-through), which while seated is the seat offset unrotated:
    /// the pin's own answer for a `ParentPart` it cannot resolve, and not the
    /// last world snapshot.
    ///
    /// `None` is a presence with no seat. [`Scene::scene_un_sit`] has already
    /// refused that at 4080's `ParentID == 0`, so there it answers no stand
    /// rather than guessing a point for a land lookup the pin never reaches;
    /// [`Scene::process_viewer_effect`] reads the same getter for a sender that
    /// may or may not be seated, and takes the pose for that `None`, which is
    /// 822's fall-through and the pin's own answer for a presence with no
    /// `ParentPart`.
    ///
    /// `pub(super)` and not private because the viewer effect walk is a sibling
    /// module of this one and reads the same `AbsolutePosition` getter; the
    /// composition itself stays here, the one computation of it.
    pub(super) fn seated_land_point(&self, agent: Uuid) -> Option<[f32; 3]> {
        let (part, offset) = self.seated_stand_seat(agent)?;
        let Some(facts) = self.objects.sit_facts(part) else {
            return Some(offset);
        };
        Some(crate::sit::seated_world_position_terms(
            facts.group_absolute,
            facts.root_rotation,
            offset,
        ))
    }

    /// The pin's `HasParcelPowers(m_host.OwnerID, GetLandObject(pos), null)`
    /// (`LSLSystemAPI.cs` 11149-11164) with the null `powers` argument, so the
    /// group-power branches never run and "no group role qualifies" (4090) holds:
    /// the land's owner, a group-owned parcel's group, an estate manager or
    /// owner, or a god. No land, or a zero user, answers false.
    fn has_parcel_powers(&self, user: Uuid, position: [f32; 3]) -> bool {
        let Some(parcels) = self.parcels.clone() else {
            return false;
        };
        let Some(parcel) = parcels.at_metres(position[0], position[1]) else {
            return false;
        };
        if user.is_nil() {
            return false;
        }
        if parcel.owner == user {
            return true;
        }
        if parcel.group_owned && parcel.group == user {
            return true;
        }
        // The two non-group powers the pin checks with a null `powers` are
        // skipped by its own `powers.HasValue` and `powers == AllowSetHome`
        // guards; what remains is the estate and the god.
        if parcels.is_estate_staff(user) {
            return true;
        }
        parcels.is_god_mode(user)
    }
}

/// `Math.Clamp(offset.Axis, -300f, 300f)` (`LSLSystemAPI.cs` 4061-4062), the SL
/// wiki's [-300, 300] m bound on each sit-target axis: a value beyond the range
/// moves to the nearest limit. `f32::clamp` compares with `<` and `>`, so a NaN
/// axis compares against neither limit and passes through, as .NET's
/// operator-based `Math.Clamp` leaves it.
fn clamp_sit_axis(axis: f32) -> f32 {
    axis.clamp(-300.0, 300.0)
}

/// `NormalizedRot` (`LSLSystemAPI.cs` 2028-2032): the rotation as a unit
/// quaternion. The pin's own test at 2031 is `len < 1e-6f || float.IsNaN(len)`:
/// a length under that band — zero included — or a NaN one reads as the
/// identity, and every other length divides through. The guard below is that
/// test clause for clause. The rotation is `[x, y, z, w]`, so the identity is
/// `[0.0, 0.0, 0.0, 1.0]`.
fn normalized_sit_rotation(rotation: [f32; 4]) -> [f32; 4] {
    let len = (rotation[0] * rotation[0]
        + rotation[1] * rotation[1]
        + rotation[2] * rotation[2]
        + rotation[3] * rotation[3])
        .sqrt();
    if len.is_nan() || len < 1e-6 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [
            rotation[0] / len,
            rotation[1] / len,
            rotation[2] / len,
            rotation[3] / len,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Math.Clamp(offset.Axis, -300f, 300f)` (`LSLSystemAPI.cs` 4061-4062): a
    /// value inside the range is left alone, one beyond it moves to the nearest
    /// limit, and a NaN axis compares against neither and passes through, as
    /// .NET's operator-based clamp leaves it.
    #[test]
    fn clamp_sit_axis_holds_an_offset_axis_to_the_range() {
        assert_eq!(clamp_sit_axis(12.5), 12.5);
        assert_eq!(clamp_sit_axis(-300.0), -300.0);
        assert_eq!(clamp_sit_axis(300.0), 300.0);
        assert_eq!(clamp_sit_axis(-400.0), -300.0);
        assert_eq!(clamp_sit_axis(1000.0), 300.0);
        assert!(clamp_sit_axis(f32::NAN).is_nan());
    }

    /// `NormalizedRot` (`LSLSystemAPI.cs` 2028-2032): the rotation as a unit
    /// quaternion, the pin's own `len < 1e-6f || float.IsNaN(len)` test at 2031
    /// reading a length under the band — zero included — or a NaN one as the
    /// identity.
    #[test]
    fn normalized_sit_rotation_makes_the_rotation_unit() {
        // Already unit: unchanged.
        assert_eq!(
            normalized_sit_rotation([0.0, 0.0, 0.0, 1.0]),
            [0.0, 0.0, 0.0, 1.0]
        );
        // Length two along w: halves to the identity.
        assert_eq!(
            normalized_sit_rotation([0.0, 0.0, 0.0, 2.0]),
            [0.0, 0.0, 0.0, 1.0]
        );
        // Length three along y: divides to one, exactly.
        assert_eq!(
            normalized_sit_rotation([0.0, 1.5, 0.0, 0.0]),
            [0.0, 1.0, 0.0, 0.0]
        );
        // Zero length and NaN length both read as the identity.
        assert_eq!(
            normalized_sit_rotation([0.0, 0.0, 0.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0]
        );
        assert_eq!(
            normalized_sit_rotation([f32::NAN, 0.0, 0.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0]
        );
        // A length under the pin's 1e-6 band reads as the identity even when
        // it is not zero (2031's `len < 1e-6f`): 2^-24 is under the band, and
        // the exact power of two makes the length exact.
        assert_eq!(
            normalized_sit_rotation([1.0 / 16777216.0, 0.0, 0.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0]
        );
        // A length just past the band divides through: 2^-18 is over 1e-6,
        // and the quotient of the two exact powers of two is exactly one.
        assert_eq!(
            normalized_sit_rotation([1.0 / 262144.0, 0.0, 0.0, 0.0]),
            [1.0, 0.0, 0.0, 0.0]
        );
    }

    /// `PrimSetSitTarget`'s value rules (`LSLSystemAPI.cs` 4058-4068): a
    /// non-zero offset is an active target holding each axis to the range and a
    /// unit rotation; the zero offset is an inactive target at the zero offset
    /// with the identity rotation, whatever rotation came with it.
    #[test]
    fn sit_target_edit_sets_an_active_or_inactive_target() {
        let ScriptFieldEdit::SitTarget {
            active,
            offset,
            rotation,
        } = Scene::sit_target_edit([400.0, -2.0, 3.0], [0.0, 0.0, 0.0, 2.0])
        else {
            panic!("a sit-target edit");
        };
        assert!(active, "a non-zero offset is an active target");
        assert_eq!(offset, [300.0, -2.0, 3.0], "the offset is clamped per axis");
        assert_eq!(
            rotation,
            [0.0, 0.0, 0.0, 1.0],
            "the rotation is normalised to unit"
        );

        let ScriptFieldEdit::SitTarget {
            active,
            offset,
            rotation,
        } = Scene::sit_target_edit([0.0, 0.0, 0.0], [0.0, 0.0, 0.6, 0.8])
        else {
            panic!("a sit-target edit");
        };
        assert!(!active, "the zero offset is an inactive target");
        assert_eq!(offset, [0.0; 3], "an inactive target is the zero offset");
        assert_eq!(
            rotation,
            [0.0, 0.0, 0.0, 1.0],
            "an inactive target is the identity rotation"
        );
    }
}
