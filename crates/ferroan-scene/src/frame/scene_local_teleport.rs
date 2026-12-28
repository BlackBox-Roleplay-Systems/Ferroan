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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (osLocalTeleportAgent 13122-13130, its four guards 13125-13128 and the
//       call 13129; OsslAgentTeleportAllowed 4500-4503 over OsslLandOwnerAllows
//       12606-12617)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (LocalTeleport 1909-2000 — the narrowing 1914-1938, the land rule
//       1940-1941, the Z raise 1949-1953, the send gate 1955, the flying legs
//       1957-1960, tpflags 1962-1964, the look legs 1966-1985, the absolute
//       position and the packet 1987-1991, the momentum 1993-1997 and the
//       terse update 1999 — with Flying 328-336, its getter at 330 and its
//       actor-gated setter at 331-335, as the flight state the packet reads)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (RequestLocalTeleport 5365-5369, and TestLandRestrictions 4593-4647,
//       which this file reaches through Scene::test_land_restrictions in
//       scene_ban_enforcement.rs rather than carrying)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// `osLocalTeleportAgent` (Q511c, P4.G14.1c): the seventh name of the
// P4.G14.1 row, and the only one of the seven whose destination is a presence
// move rather than a teleport request.
//
// The pin's body is `LSLSystemAPI.cs` 13123-13130 at Pin10 `7dbaf74dd6`, and
// it runs four legs and nothing else — no `OsslCheck`, no `ScriptSleep`, no
// value:
//
//   1. `UUID.TryParse(agent, out UUID agentId)`, which refuses silently (13125);
//   2. `World?.GetScenePresence(agentId)` (13126);
//   3. `presence.IsDeleted || presence.IsInTransit`, which refuses silently (13127);
//   4. `OsslAgentTeleportAllowed(agentId, presence.AbsolutePosition)`, which also
//      refuses silently (13128) — unlike the six Q511 bodies, none of which
//      sleep here either, but every one of which sleeps 500 or 5000 ms on a
//      refused *gate*.
//
// and then hands the three vectors and the flag word to `World.RequestLocalTeleport`
// (`Scene.cs` 5365-5369), one line into `ScenePresence.LocalTeleport`
// (`ScenePresence.cs` 1909-2000). That method is the bulk of this file, and
// this row's subject is the leg inside it at 1940-1941:
//
//     if (!m_scene.TestLandRestrictions(UUID, out string _, ref newpos.X, ref newpos.Y))
//         return ;
//
// [`Scene::test_land_restrictions`] is that rule, and **this row** ports it:
// `scene_ban_enforcement.rs` held the judgements the rule composes — the access
// list, `IsEitherBannedOrRestricted`'s two halves and their estate legs,
// `GetNearestAllowedParcel`'s ranking — and `enforce_bans`, the eject, read
// those judgements directly, so at the row's base the name
// `test_land_restrictions` appears in no `.rs` file and no port of
// `TestLandRestrictions` existed at all. This door is the rule's only
// production caller. The rule is the one copy of the ban rule in the crate and
// this one reaches it rather than carrying its own, which is what the brief
// named as a finding; the eject, the freeze and the land-management force
// still read the judgements and were not given a reason to change.
//
// The two doors are not one door, and the eight differences are the reason
// this row takes its own path instead of stretching `Request::Teleport`.
// `EntityTransferModule.TeleportAgentWithinRegion` (`EntityTransferModule.cs`
// 703-776) is the viewer's, and `Request::Teleport` (frame.rs 13490) is its
// Ferroan counterpart; `ScenePresence.LocalTeleport` is the script's:
//
// * an out-of-region position. The viewer's door substitutes `(128, 128, 128)`
//   (710-719) and then the default landing point at `(128, 128, 22.5)`
//   (722-723). `LocalTeleport` narrows to `0.1f` inside the edge (1914-1938)
//   and moves on: [`clamp_local_position`].
// * the Z bound. The viewer's door clamps to `MinSimulationHeight` and
//   `MaxSimulationHeight` (734-737) and refuses a non-finite limit (729).
//   `LocalTeleport` raises Z to the ground limit and writes nothing else
//   (1949-1953). Ferroan applies the same two constants here anyway, for the
//   reason [`place_teleport`]'s guard gives: the stand-in integrates the pose
//   and a position does reach the wire. A recorded divergence, and
//   docs/found/Q511c.md carries it.
// * the land rule. The viewer's door has its landing-point check **commented
//   out** (739-745). `LocalTeleport` runs `TestLandRestrictions` and refuses.
// * the velocity. The viewer's door zeroes it (764) and writes zero through
//   `Teleport` (765). `LocalTeleport` keeps the caller's, and writes it only
//   under `(flags & 1)` (1993-1997).
// * the rotation. The viewer's door calls `RotateToLookAt` (763).
//   `LocalTeleport` does not: it reads `Lookat`, may replace it, and sends a
//   look vector. The presence's own rotation is left where it was.
// * the packets. The viewer's door sends `SendTeleportStart` (752) and then
//   `SendLocalTeleport` (761). `LocalTeleport` sends `SendLocalTeleport` (1988)
//   and nothing before it, and only when `(flags & 0x1e)` admits (1955).
// * the flying flag. The viewer's door only *adds* `IsFlying` (746-747).
//   `LocalTeleport` sets or clears `Flying` from bits 8 and 16 (1957-1960),
//   and the flag it sends is the presence's after those two legs (1963-1964).
// * the Godlike fold. `EntityTransferModule.Teleport` folds the region's cached
//   godlike flag into what it sends (628-633), and the viewer's door rides it.
//   `LocalTeleport` builds `tpflags` from `ViaLocation` and `IsFlying` alone
//   (1962-1964), so no fold happens here and none is added on the circuit's
//   arm either.
//
// Two legs the pin runs first have no counterpart or a deferred one.
// `EndCarry()` (1912) releases the object that carried the avatar, and Ferroan
// keeps no carried set on the presence — the note Q658a left at
// `scene_parcel_freeze_eject.rs` 290-293 is the same one.
// `ResetMoveToTarget()` (1946-1947) does have one, through
// [`Body::reset_move_to_target`], the call `force_avatar_to_position` and
// `stop_move_to_target` already make. `SendTerseUpdateToAllClients()` (1999) is
// left to the next tick's `update_presences`, the deferral Q653's forced
// position and Q658a's eject already take.
//
// A fragment of the frame's own state machine, not a standalone module: every
// item it reads is declared in `frame.rs` or above it in this tree, and the
// `use super::*` below brings the frame's imports in.

use super::*;

use ferroan_diag::{Kind, SCRIPT_TELEPORT_NONFINITE_VELOCITY, drop_bound};

/// `(flags & 1)`, `ScenePresence.LocalTeleport` 1993: the momentum leg. The
/// same bit also chooses which velocity the look reads at 1977-1980.
const LOCAL_TP_MOMENTUM: u32 = 1 << 0;
/// `(flags & 2)`, 1968: the look comes from the call's own look vector.
const LOCAL_TP_LOOK_REQUEST: u32 = 1 << 1;
/// `(flags & 4)`, 1975: the look comes from a velocity.
const LOCAL_TP_LOOK_VELOCITY: u32 = 1 << 2;
/// `(flags & 8)`, 1957: `Flying = true`.
const LOCAL_TP_FLYING_ON: u32 = 1 << 3;
/// `(flags & 16)`, 1959: `Flying = false`.
const LOCAL_TP_FLYING_OFF: u32 = 1 << 4;
/// `(flags & 0x1e)`, 1955: the send gate. Bits 1 to 4 are the two look legs and
/// the two flying legs, so any of them opens the gate and the whole word is the
/// gate. Bit 0 is **not** one of them and the mask leaves it out on purpose:
/// the momentum leg is applied under `LOCAL_TP_MOMENTUM` alone, outside this
/// test, so a word carrying bit 0 alone moves the presence and sends nothing.
/// That is the pin's own shape - 1993-1997 sits after the gate's `else` at
/// 1990-1991 - and it is what the recording's `no-packet` section and
/// `a_non_finite_velocity_is_refused_and_counted` both rely on. A comment here
/// naming the momentum leg as a gate bit would say the opposite of all three.
const LOCAL_TP_SEND_GATE: u32 = 0x1e;
/// 1916, 1922, 1929 and 1935's inset: an axis at or past an edge is put
/// `0.1f` inside it, a tenth of a metre and not the land rule's half.
const LOCAL_CLAMP_INSET: f32 = 0.1;
/// 1949's `Appearance is null ? 0.8f`: already the half height, so the
/// fallback is the half and not a height.
const NULL_APPEARANCE_HALF_HEIGHT: f32 = 0.8;
/// 1972 and 1983's threshold: a normalised look that moved less than this on
/// both axes leaves the presence's own `Lookat` in place.
const LOOKAT_STEP: f32 = 0.001;
/// The length floor [`normalize3`] refuses to divide by, the crate's own
/// (`motion.rs` 185's `LENGTH_EPSILON`, which that module keeps private).
const LOOK_LENGTH_EPSILON: f32 = 1.0e-7;

/// The three vectors and the flag word `osLocalTeleportAgent` hands
/// `World.RequestLocalTeleport` (`Scene.cs` 5365-5369) and on into
/// `ScenePresence.LocalTeleport` (1909). The marker's `args=svvvi` names the
/// order: the agent text, then position, velocity and look, then the flags.
#[derive(Clone, Copy, Debug)]
struct LocalTeleportCall {
    position: [f32; 3],
    velocity: [f32; 3],
    look_at: [f32; 3],
    /// The pin's `int flags`, carried as the bit pattern its six tests read.
    /// A negative word keeps the pattern, so `& 0x1e` and the rest answer as
    /// they do in C#.
    flags: u32,
}

/// `Vector3.Normalize` (OpenMetaverse.Types) as `ScenePresence.Lookat` (652)
/// and `LocalTeleport` (1971, 1982) call it: the length over the three
/// components and each divided by it. A length at or below the floor leaves the
/// vector zero, the answer `motion.rs`'s `normalize_in` gives for the same
/// floor and the one a zero `Lookat` gives when a presence has not sampled a
/// camera yet.
fn normalize3(value: [f32; 3]) -> [f32; 3] {
    let length = (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt();
    if length > LOOK_LENGTH_EPSILON {
        [value[0] / length, value[1] / length, value[2] / length]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// `ScenePresence.LocalTeleport` 1914-1938's position half: an axis at or
/// below zero goes to `0.1f`, one at or past the region's size goes to the
/// size less `0.1f`, and an axis inside keeps its value. A `NaN` axis keeps
/// itself, because both of the pin's comparisons are false for one.
///
/// The velocity half of the same two chains is [`clamp_teleport_velocity`],
/// already ported for the viewer's door by Q511b, and it reads the position
/// this has not yet written: the pin runs the two halves inside one pair of
/// `if`/`else if` chains (1914-1925 and 1927-1938), so the velocity test at
/// 1917 reads `newpos.X` **before** the assignment at 1916 and the position
/// this returns is not yet the one the velocity test saw.
fn clamp_local_position(position: [f32; 3], size_x: f32, size_y: f32) -> [f32; 3] {
    let mut clamped = position;
    if clamped[0] <= 0.0 {
        clamped[0] = LOCAL_CLAMP_INSET;
    } else if clamped[0] >= size_x {
        clamped[0] = size_x - LOCAL_CLAMP_INSET;
    }
    if clamped[1] <= 0.0 {
        clamped[1] = LOCAL_CLAMP_INSET;
    } else if clamped[1] >= size_y {
        clamped[1] = size_y - LOCAL_CLAMP_INSET;
    }
    clamped
}

/// The finite guard both local-teleport doors run on the clamped velocity, and
/// the readout Q511b owed the row that binds `osLocalTeleportAgent`
/// ([the oracle note](../../../../docs/testing/oracles/local-teleport.md),
/// [the crate entry](../../entries/local-teleport-q511b.md)).
///
/// The clamp does not filter a non-finite component — `NaN < 0` and `NaN > 0`
/// are both false, so 1917 and 1923 leave one in place — and the pin stores it
/// (1996) and sends it (1999). What the guard protects is the stand-in's next
/// step and not the packet: `step_physics` integrates `physics_velocity`
/// through `walk::integrate` and `walk::fail_border`, whose border correction
/// doubles the velocity (`crates/ferroan-scene/src/walk.rs` 135-142), so an
/// infinity left in one leaves an infinite position behind and a position does
/// reach the wire. The guard is therefore a finiteness test and **not** a bound
/// on the magnitude: `f32::MAX` is finite, passes, and the doubling then
/// overflows on its own, which is what the pin's own `max-finite` recording row
/// requires Ferroan to match.
///
/// `script.teleport-nonfinite-velocity` is configured at zero and observed at
/// one, the arrival that crossed it: nothing counts a non-finite velocity past
/// the first, [`drop_bound`] logging that one in full on target
/// `ferroan::limit` and summarising the rest of the minute. A script reaches it
/// through the call's own velocity vector, and the two arms that share this
/// helper are told apart by the route it names — the viewer's door, whose one
/// production caller still hardcodes `[0.0; 3]`
/// (`crates/ferroan-region/src/scene_call.rs` 172) and so cannot reach the bound
/// today, and this script door, which can.
pub(super) fn finite_teleport_velocity(clamped: [f32; 3], route: &'static str) -> [f32; 3] {
    if clamped.iter().all(|component| component.is_finite()) {
        clamped
    } else {
        drop_bound(SCRIPT_TELEPORT_NONFINITE_VELOCITY, Kind::Hard, 0, 1, route);
        [0.0, 0.0, 0.0]
    }
}

/// `ScenePresence.Lookat` (648-656): `(CameraAtAxis.X, CameraAtAxis.Y, 0)`
/// normalised. Ferroan holds the camera axes on the body's motion record, so
/// the same three components are read from there, and a presence the arrival
/// has not sampled answers the zero vector a zero length does.
fn presence_lookat(avatar: &Avatar) -> [f32; 3] {
    let camera = avatar.body.view().camera_at;
    normalize3([camera[0], camera[1], 0.0])
}

/// 1968-1974 and 1975-1985's shared shape: the vector's Z dropped, it
/// normalised, and taken only when it moved at least `LOOKAT_STEP` on an axis.
/// `None` is the pin's own "leave `lookat` alone": a zero vector normalises to
/// zero and a vector under the step normalises to something under it, and both
/// leave 1966's `Lookat` in place rather than replacing it with a heading the
/// caller did not ask for.
fn look_from(vector: [f32; 3]) -> Option<[f32; 3]> {
    let mut flat = vector;
    flat[2] = 0.0;
    let flat = normalize3(flat);
    if flat[0].abs() > LOOKAT_STEP || flat[1].abs() > LOOKAT_STEP {
        Some(flat)
    } else {
        None
    }
}

impl Scene {
    /// `osLocalTeleportAgent` (`LSLSystemAPI.cs` 13123-13130 at Pin10
    /// `7dbaf74dd6`), the seventh and last name of the P4.G14.1 row.
    ///
    /// Four silent refusals and one move, and no gate, no sleep and no value on
    /// any of them: the pin's body carries no `OsslCheck` — which is why the
    /// binding's marker reads `gate=none` and the generated arm runs no
    /// master-switch test — and its `OsslAgentTeleportAllowed` refusal is a bare
    /// `return` where the six Q511 bodies each run a `ScriptSleep` of 500 or
    /// 5000 ms.
    ///
    /// One of the pin's legs has no counterpart here and the divergence is
    /// D250's, not this row's. `IsDeleted`: Ferroan holds no deleted-presence
    /// state, a departure removes the presence, so the map's membership is both
    /// legs — the reading [`ServerTeleportRefusal::NoPresence`] already gives
    /// and Q615 records. `IsInTransit`, the other disjunct of 13127, is refused
    /// below, on a flag the presence stores from the word every arriving update
    /// carries; the circuit owns the transfer and not the frame, so what the
    /// frame holds is that word sampled per packet and the field's own comment
    /// says how wide the lag is. The circuit's own door treats the same flag
    /// differently and stays so: it refuses an in-transit move with
    /// `FAIL_INCOMPLETE`, where this body sends a packet and not a refusal,
    /// because the pin sends nothing at all on this path. `scene_os_teleport`
    /// records the same pair for the six.
    ///
    /// The pin does **not** test `IsChildAgent` here, unlike `OsslTeleportTarget`
    /// (4510-4513), which the six Q511 bodies run and which this handler
    /// therefore does test (frame.rs 33817-33822). A child agent is moved by
    /// this call, as it is at the pin.
    pub(super) fn scene_local_teleport_agent(
        &mut self,
        call: &SceneCall,
        map: Option<&Heightmap>,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        // The pin's answer for a refusal of every kind: nothing run, nothing
        // slept, and no value pushed.
        let gone = || SceneAnswer::Value(SceneValue::Void);
        // 1. `UUID.TryParse` (13125). The agent is the call's first text and
        //    anything that is not one refuses silently. The generated arm
        //    checked the marker's counts before the bridge ran, so a call
        //    without its agent is the shape that check cannot produce.
        let Some(text) = call.args.texts.first() else {
            return SceneAnswer::Failed("osLocalTeleportAgent arrived without its agent".into());
        };
        let Some(agent) = try_parse_uuid(&String::from_utf8_lossy(text)) else {
            return gone();
        };
        // 2 and 3 (13126-13127). `World?.GetScenePresence(agentId)`, then the
        //    presence's two legs. The position leg 4 reads is
        //    `presence.AbsolutePosition`, whose Ferroan counterpart is
        //    `pose.position`: the world position for a standing avatar and the
        //    seat's world position for a sitting one (`sit.rs` 119), which is
        //    what the pin's getter answers at 788-790 for both.
        let Some(avatar) = self.presences.get(&agent) else {
            return gone();
        };
        //    13127's second disjunct, in the pin's own position — after the
        //    presence is found and before `OsslAgentTeleportAllowed` and before
        //    the move. The flag is the presence's own, stored from the word the
        //    arriving update carries, and the recording's `in-transit` section is
        //    this return: the seat and the avatar both at (128, 128, 25), no
        //    `packet` line, and the script's own `llSay` still run.
        if avatar.in_transit {
            return gone();
        }
        let position = avatar.pose.position;
        // The host, which `OsslAgentTeleportAllowed` reads `m_host.OwnerID` off
        // (4501) and `OsslLandOwnerAllows` reads its group off (12617). The pin
        // never tests `m_host` for null in this body, because a running script
        // always has one; a part the region no longer holds answers `None` and
        // the six Q511 bodies run nothing for it (frame.rs 33772-33786), so this
        // one does too.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone();
        };
        let Some((owner, group)) = self.with_target(local_id, |target| {
            (target.part.owner_id, target.part.group_id)
        }) else {
            return gone();
        };
        // 4 (13128). `OsslAgentTeleportAllowed(agentId,
        //    presence.AbsolutePosition)`: the part's owner, the grant, or the
        //    land under the target. The position the land leg reads is the
        //    target's own and not the calling part's, exactly as the six bodies
        //    pass it (4525, 4549, 4582).
        if !self.os_teleport_allowed(call, local_id, owner, group, agent, position) {
            return gone();
        }
        // 5 (13129). `World.RequestLocalTeleport(presence, position, velocity,
        //    lookat, flags)`. The three vectors are the call's slots 0 to 2 in
        //    the marker's order and the word is its one integer; a marker that
        //    carried fewer could not have reached this arm, so the defaults are
        //    the internal mismatch's and not a refusal.
        let request = LocalTeleportCall {
            position: *call.args.vectors.first().unwrap_or(&[0.0; 3]),
            velocity: call.args.vectors.get(1).copied().unwrap_or([0.0; 3]),
            look_at: call.args.vectors.get(2).copied().unwrap_or([0.0; 3]),
            flags: call.args.ints.first().copied().unwrap_or(0) as u32,
        };
        self.apply_local_teleport(agent, request, map, physics);
        gone()
    }

    /// `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1909-2000 at Pin10
    /// `7dbaf74dd6`), the move `osLocalTeleportAgent` reaches and the one this
    /// row's refusal sits inside.
    ///
    /// The pose is written here and the packet is the circuit's:
    /// [`ServerTeleport::RequestLocalTeleport`] carries what 1988 sends, and
    /// only when the 1955 gate admitted it. The split is D250's — the frame owns
    /// the landing rule and the presence, the circuit owns the seat and the
    /// viewer packets — and it is why this method answers nothing: the pin's
    /// method returns `void` too.
    fn apply_local_teleport(
        &mut self,
        agent: Uuid,
        request: LocalTeleportCall,
        map: Option<&Heightmap>,
        physics: Option<&Physics>,
    ) {
        // `RegionInfo.RegionSizeX/Y`, the same two fields 1920, 1922, 1933 and
        // 1935 read and [`Scene::test_land_restrictions`] reads inside 1940,
        // through the one read the rule shares so the two doors cannot disagree
        // about the region's size.
        let (size_x, size_y) = self.region_size_metres();
        // 1912: `EndCarry()`. Ferroan keeps no carried set on the presence, so
        //    there is nothing to release (Q658a's note).
        // 1914-1938: the position clamp, then the velocity clamp over the
        //    position the clamp has not yet written, for the reason
        //    [`clamp_local_position`] gives.
        let clamped = clamp_local_position(request.position, size_x, size_y);
        let raw_velocity =
            clamp_teleport_velocity(request.velocity, request.position, size_x, size_y);
        let velocity = finite_teleport_velocity(raw_velocity, "os-local-teleport-agent");
        // 1940-1941: **the land rule, and this row's subject.** The pin's
        //    `out string _` drops the reason and its `return` drops the position
        //    the rule clamped and possibly moved, so a refusal writes nothing at
        //    all: no pose, no flying, no momentum, no packet. The moved position
        //    the rule answers is what the rest of this method reads, not the
        //    clamped one, which is what `ref newpos.X` / `ref newpos.Y` at 1940
        //    hand back.
        let restriction = self.test_land_restrictions(agent, clamped);
        if !restriction.allowed {
            return;
        }
        let mut position = restriction.position;
        // 1943-1944: `IsSitting` and `StandUp()`. The pin's `StandUp()` here
        //    takes no argument and Ferroan's `Body::stand_up` adds no actor, as
        //    Q653's forced move already records; the seat claim, the zeroed
        //    velocity and the corrected block go through `clear_seat`, the
        //    helper the re-sit path and the viewer's teleport arm use
        //    (frame.rs 13550-13556), for the reason that arm's own comment
        //    gives. The zeroed velocity is overwritten again at 1996 when the
        //    momentum bit admits, and the pin's order is the same one.
        if self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.body.is_sitting())
        {
            self.clear_seat(agent);
        }
        // 1946-1947: `m_movingToTarget` and `ResetMoveToTarget()` (3311-3328),
        //    the same two the land-management force and the NPC stop make.
        if self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.body.move_to().is_some())
        {
            let now = clock_ms(Instant::now());
            if let Some(avatar) = self.presences.get_mut(&agent) {
                avatar.body.reset_move_to_target(now);
            }
        }
        // 1949-1953: the Z raise, over the ground this frame's map answers.
        let half_height = self
            .viewers
            .get(&agent)
            .map(|viewer| viewer.link.look.height * 0.5)
            .unwrap_or(NULL_APPEARANCE_HALF_HEIGHT);
        let ground = map
            .map(|map| map.height_at(position[0], position[1]))
            .unwrap_or(DEFAULT_HEIGHT);
        let limit = ground + half_height + 0.1;
        if position[2] < limit {
            position[2] = limit;
        }
        // The pin stops here on Z: 1952-1953 raise it and nothing bounds it,
        // where the viewer's door clamps to `MinSimulationHeight` and
        // `MaxSimulationHeight` (`EntityTransferModule.cs` 734-737). Ferroan's
        // stand-in integrates the pose and a position reaches the wire, so the
        // same two constants `place_teleport` ends with are applied here too,
        // and the divergence is recorded in docs/found/Q511c.md. A `NaN` stays
        // `NaN`, as it does at frame.rs 14062-14063, and a limit that is not
        // finite leaves the raise unfired for the same reason 1952's `<` does.
        position[2] = position[2].clamp(MIN_HEIGHT, MAX_HEIGHT);
        // The Jolt character's carry, read before the pose below takes the
        // presence mutably, as the viewer's arm does (frame.rs 13534-13541).
        let carry = self
            .characters
            .get(&agent)
            .filter(|seat| seat.placed())
            .map(|seat| seat.handle);
        // 1957-1960 read `Flying` through its getter and write it through its
        //    setter, both inside the 1955 gate; the local is read here and the
        //    legs below set it under that same gate, as they did before this
        //    correction moved the write.
        let mut flying = self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.body.flying());
        // 1955-1991: the send gate. The `else` at 1990-1991 moves the presence
        //    and sends nothing, so no spec goes to the circuit for it.
        let mut sent = None;
        if request.flags & LOCAL_TP_SEND_GATE != 0 {
            // 1957-1960: `Flying`, set or cleared and left alone otherwise.
            //    The legs write through [`Body::set_flying`], which is the
            //    pin's property and not the local, so that 1963 below reads
            //    back a state the body holds. The write at the pose stays where
            //    it was and, for a gate that opened, writes the same value a
            //    second time; for a gate that stayed shut nothing here moves and
            //    the pose's write is the whole of it, as it was.
            if request.flags & LOCAL_TP_FLYING_ON != 0 {
                flying = true;
            } else if request.flags & LOCAL_TP_FLYING_OFF != 0 {
                flying = false;
            }
            if let Some(avatar) = self.presences.get_mut(&agent) {
                avatar.body.set_flying(flying);
            }
            // 1962-1964: `tpflags`, `ViaLocation` plus `IsFlying` when the
            //    avatar flies. No `Godlike` fold, which the viewer's door gets
            //    from `EntityTransferModule.Teleport` (628-633) and this one
            //    never reaches.
            //
            //    1963 reads `Flying` — the **getter** at 330,
            //    `PhysicsActor != null && PhysicsActor.Flying` — and not the
            //    bit the call asked for, because the setter at 331-335 is
            //    `if (PhysicsActor != null) PhysicsActor.Flying = value` and
            //    writes nothing at all when there is no actor. So the two are
            //    different words and the packet carries the second: a force-fly
            //    on a presence with no physics actor asks for flight, gets
            //    nothing written, and sends `ViaLocation` alone. [`Body::flying`]
            //    is that getter (motion.rs 991-993, whose own comment says
            //    "true only with a physics actor that flies"), so the flag is
            //    read back off the body after the legs wrote it and not taken
            //    from the request. The review measured the difference: 8208
            //    here against 16 on Pin10 for the same admitted force-fly with
            //    the actor removed.
            let effective = self
                .presences
                .get(&agent)
                .is_some_and(|avatar| avatar.body.flying());
            let mut tp_flags = TELEPORT_VIA_LOCATION;
            if effective {
                tp_flags |= TELEPORT_IS_FLYING;
            }
            // 1966-1985: the look. 1966's `Lookat` is the presence's own camera
            //    axis, and the call's vector or a velocity replaces it only when
            //    the normalised result moved at least `LOOKAT_STEP` on an axis.
            let mut look_at = self
                .presences
                .get(&agent)
                .map(presence_lookat)
                .unwrap_or([0.0, 0.0, 0.0]);
            if request.flags & LOCAL_TP_LOOK_REQUEST != 0 {
                if let Some(look) = look_from(request.look_at) {
                    look_at = look;
                }
            } else if request.flags & LOCAL_TP_LOOK_VELOCITY != 0 {
                // 1977-1980: the call's velocity when the momentum bit is set
                //    and the presence's own otherwise. Both are the clamped
                //    value the pin holds at this point: `newvel` because
                //    1914-1938 wrote it, and `m_velocity` because 1996 writes
                //    that field and the pose carries it.
                let source = if request.flags & LOCAL_TP_MOMENTUM != 0 {
                    velocity
                } else {
                    self.presences
                        .get(&agent)
                        .map(|avatar| avatar.pose.velocity)
                        .unwrap_or([0.0; 3])
                };
                if let Some(look) = look_from(source) {
                    look_at = look;
                }
            }
            sent = Some((look_at, tp_flags));
        }
        // 1987 and 1991: `AbsolutePosition = newpos`, on both arms of the gate.
        //    The pin's setter reaches the physics actor (829-839) and keeps
        //    `m_pos` only while `ParentID == 0` (842-843); the stand at 1943
        //    left the presence unseated, so the pose is the whole of it, as
        //    Q658a's note records for the same write.
        // 1993-1997: the momentum, under the bit alone.
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return;
        };
        avatar.body.set_flying(flying);
        avatar.pose.position = position;
        if request.flags & LOCAL_TP_MOMENTUM != 0 {
            // `PhysicsActor?.SetMomentum(newvel)` (1995) and
            //    `m_velocity = newvel` (1996). The pose's velocity is the
            //    wire-facing `m_velocity`, the step velocity is what the
            //    stand-in's next step walks from and the carry is what the Jolt
            //    character takes, as frame.rs 13565-13588 records for the same
            //    three writes. The carry takes the **raw** clamped value, a
            //    non-finite one included, so the worker's own guard refuses and
            //    counts it and the carry it already holds stays; the pose and
            //    the stand-in take the survivor, for the reason
            //    [`finite_teleport_velocity`] gives.
            avatar.pose.velocity = velocity;
            // The step velocity, `JoltCharacter._velocity` (392), and the carry
            //    the backend takes at 397-398 below.
            avatar.body.set_step_velocity(velocity);
            avatar.body.clear_contact();
            //    **And what 1993-1997 does not do is clear the movement
            //    request.** `SetMomentum` (378) reaches `CarryOn` (390-400),
            //    which writes `_velocity`, hands the momentum to the backend as
            //    a carry, and then calls `PushMovement()` (399) — and
            //    `PushMovement` (239-248) sends `ToS(DesiredVelocity())` (245),
            //    `DesiredVelocity` (254-265) scaling the **still-held**
            //    `_targetVelocity`. An avatar holding forward keeps holding
            //    forward across a momentum write; the pin's own comment at
            //    393-396 says why the carry gives way to the controls rather
            //    than the other way round.
            //
            //    Ferroan's `_targetVelocity` is `motion.target_velocity`, the
            //    field [`Body::request_velocity`] reads and Q153c's character
            //    owner feeds to `SetCharacterMovement` (motion.rs 1380-1388).
            //    The call this leg used to make, [`Body::halt_command`], is the
            //    port of the **viewer's** door — `sp.Velocity = Vector3.Zero`
            //    at `EntityTransferModule.cs` 764 with a new actor at rest —
            //    and it zeroes that field (motion.rs 953-956). Calling it here
            //    turned a held forward request of (2.4576, 0, 0) into
            //    (0, 0, 0), the measurement the review took, and left the
            //    stand-in stepping from nothing while the pin re-sent the
            //    request. It is dropped. The two fields it zeroed are answered
            //    elsewhere: `physics_velocity` by `set_step_velocity` above,
            //    and `target_velocity` by nothing at all, which is the pin's
            //    own answer. The viewer's door keeps its own `halt_command`,
            //    where 764 really does write zero.
            if let (Some(physics), Some(handle)) = (physics, carry) {
                let _ = physics.set_scene_character_carry(handle, raw_velocity);
            }
        }
        // 1988: `ControllingClient.SendLocalTeleport(newpos, lookat, tpflags)`,
        //    and the only packet this door sends; the position it carries is the
        //    one written above. 1999's `SendTerseUpdateToAllClients` is left to
        //    the next tick's `update_presences`, the deferral Q653 and Q658a
        //    already take.
        if let Some((look_at, tp_flags)) = sent {
            let _ = self.server_teleport(
                agent,
                ServerTeleport::RequestLocalTeleport {
                    position,
                    look_at,
                    flags: tp_flags,
                },
            );
        }
    }
}
