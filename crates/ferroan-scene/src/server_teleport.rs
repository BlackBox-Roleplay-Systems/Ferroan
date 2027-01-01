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
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region-side teleport door (Q482c): the spec a caller hands the frame
//! when the region itself starts a teleport, and the refusals it answers.
//!
//! The pin's script layer reaches the region through three entries
//! (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10 `7dbaf74dd6`:
//! `llTeleportAgentHome` 4452-4473 calls `World.TeleportClientHome`,
//! `llTeleportAgent` 4599-4635 and `llTeleportAgentGlobalCoords` 4638-4652
//! call `World.RequestTeleportLocation` / `World.RequestTeleportLandmark`,
//! and the `osTeleport*` bodies call `World.RequestTeleportLocation` too).
//! `Scene.RequestTeleportLocation` and `Scene.TeleportClientHome`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 5382-5473, 3854-3866)
//! hand those to `EntityTransferModule.Teleport` / `.TeleportHome`, which send
//! the packets and, for a far destination, the region-to-region transfer.
//! Ferroan splits the same work three ways: the frame owns this spec and the
//! presence check (`Scene.RequestTeleportLocation`'s `GetScenePresence` leg),
//! the region routes it to the agent's circuit seat, and the circuit runs the
//! checks and the sends the viewer's own `TeleportLocationRequest` already
//! rides (`crates/ferroan-client/src/circuit.rs` `local_teleport` and
//! `begin_hop`).
//!
//! A fourth entry does not fit that split, and Q511c added its own variant
//! rather than stretch it: `osLocalTeleportAgent` (`LSLSystemAPI.cs`
//! 13123-13130) ends at `World.RequestLocalTeleport` (`Scene.cs` 5365-5369),
//! one line into `ScenePresence.LocalTeleport`, which is a presence move with
//! no entity-transfer module behind it. The frame owns that move whole and the
//! circuit owns only the packet it sends — [`ServerTeleport::RequestLocalTeleport`].
//!
//! The LSL bodies' own legs — the `IsTeleportAuthorized` and `SlTeleportTarget`
//! gates, the throttle, the `SendTeleportStart(DisableCancel)` the body sends
//! before `World.TeleportClientHome`, and the sleeps — belong to the binding
//! row (Q482b), not to this door. This module is the narrow internal call
//! that row binds; nothing here binds an LSL function.

use std::sync::Arc;

use uuid::Uuid;

/// One server-initiated teleport, as the pin's three region entries name it.
///
/// The circuit owns the packets: `WithinRegion` and `Region` run the same
/// checks and sends as the viewer's `TeleportLocationRequest` (the module's
/// `CompareRegionHandles` decides which), and `Home` resolves the agent's
/// stored home first (`EntityTransferModule.TeleportHome` 1679-1757) and then
/// rides the `Region` path with `SetLastToTarget | ViaHome`.
///
/// The variant is `Clone` and not `Copy` since Q511: `RegionName` carries the
/// destination's name, and a name is heap text. The other three stay cheap to
/// move whatever the derive says.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerTeleport {
    /// `World.RequestTeleportLocation` with this region's own handle: the
    /// `llTeleportAgent` empty-landmark leg and the in-region `osTeleportAgent`
    /// forms. The circuit answers with the handle its arrival carries, so the
    /// caller never names one.
    WithinRegion {
        position: [f32; 3],
        look_at: [f32; 3],
        /// The `TeleportFlags` the pin's caller passes — `ViaLocation` for the
        /// LSL and OSSL bodies read here. `Godlike` and `IsFlying` are added
        /// downstream, as `EntityTransferModule.Teleport` and
        /// `TeleportAgentWithinRegion` add them.
        flags: u32,
    },
    /// `World.RequestTeleportLocation` with a far handle: the neighbour
    /// region, the `llTeleportAgentGlobalCoords` and grid-coordinate
    /// `osTeleportAgent` forms, and a landmark once Q482b resolves it
    /// (`RequestTeleportLandmark` reduces to this entry with
    /// `SetLastToTarget | ViaLandmark`).
    Region {
        handle: u64,
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
    },
    /// `World.RequestTeleportLocation` with a destination the caller names by
    /// region name rather than by handle (Q511): the `osTeleportAgent` and
    /// `osTeleportOwner` region-name forms hand a foreign name to
    /// `Scene.RequestTeleportLocation`, which resolves it through
    /// `GridService.GetRegionByName(RegionInfo.ScopeID, regionName)` and
    /// answers `SendTeleportFailed("The region '<name>' could not be found.")`
    /// on a zero handle (`Scene.cs` 5402-5417 at Pin10 `7dbaf74dd6`). The
    /// lookup leaves the loop the way the home read does: the pin reaches it
    /// from `Util.FireAndForget`'s thread, not the script's, so the circuit
    /// runs it off its own loop and pushes the answer back on the seat, and
    /// the frame never blocks on it (D6).
    RegionName {
        /// The destination's name, the script's own text. It crossed the
        /// bridge in a scene text slot, bounded by `script.chunk-bytes`
        /// (docs/LIMITS.md) before it reached here; the pin caps no name
        /// either, and the grid store reads it as a LIKE pattern.
        name: Box<str>,
        /// `RegionInfo.ScopeID`, the scope the pin's lookup passes
        /// (`Scene.cs` 5407). The frame holds it as its simulator geometry
        /// carries it, so the region's source needs no second reading.
        scope: Uuid,
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
    },
    /// `World.RequestTeleportLandmark` (Q482e): the destination a landmark
    /// asset names, which `EntityTransferModule.RequestTeleportLandmark`
    /// (`Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/
    /// EntityTransferModule.cs` 1638-1668 at Pin10 `7dbaf74dd6`) reduces to
    /// `RequestTeleportLocation` with `SetLastToTarget | ViaLandmark`. Those
    /// two are the module's flags and not the caller's, so this variant carries
    /// no `flags` field and the circuit adds them, as it does for
    /// [`ServerTeleport::Home`]; the other three variants carry the flags their
    /// pin caller passes. The
    /// landmark's own region identifier goes to the grid the way the pin's
    /// `GridService.GetRegionByUUID(UUID.Zero, lm.RegionID)` takes it — with
    /// the null scope, not `RegionInfo.ScopeID`, which is what the
    /// [`ServerTeleport::RegionName`] leg passes — and the lookup leaves the
    /// loop as `Home` and `RegionName` do, so the frame never blocks on it
    /// (D6). The landmark's position may be replaced on the way: the pin
    /// reduces it through `Util.CompareRegionHandles` against the row the grid
    /// answers, and keeps the landmark's own position when the reduction fails.
    /// A grid miss is not a refusal of this spec but the pin's
    /// `SendTeleportFailed("Landmark region not found")`, which the circuit
    /// sends; [`ServerTeleportRefusal`] has no variant for it.
    Landmark {
        /// `AssetLandmark.RegionID` — the destination's universal identifier,
        /// as the asset's `region_id` line named it. The decode refuses a
        /// landmark whose `region_id` is absent, unparsable or nil, so this is
        /// never nil here.
        region_id: Uuid,
        /// `AssetLandmark.RegionHandle` — the handle the landmark itself
        /// carries, and the first argument the pin's `CompareRegionHandles`
        /// takes. It is **not** the destination: that is the handle the grid's
        /// row carries, and the two differ for a landmark whose region has
        /// moved since it was written.
        region_handle: u64,
        /// `AssetLandmark.Position`, the position inside the destination the
        /// landmark names, and the second argument to the same compare. The
        /// reduction may replace it; when the compare fails the pin keeps this
        /// one, so it is carried either way.
        position: [f32; 3],
        look_at: [f32; 3],
    },
    /// `World.RequestLocalTeleport` (Q511c, P4.G14.1c): the script door, and
    /// the one variant whose presence move has **already happened**. The frame
    /// ran `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1909-2000 at
    /// Pin10 `7dbaf74dd6`) — the clamp, the land-restriction refusal, the stand
    /// up, the Z raise, the flying and momentum legs — and this spec carries
    /// only what that method sends at 1988, `SendLocalTeleport(newpos, lookat,
    /// tpflags)`.
    ///
    /// So the circuit's work here is one packet and not the run the other
    /// variants ride. There is no `SendTeleportStart`: `LocalTeleport` never
    /// sends one, and the `TeleportStart` the circuit puts in front of every
    /// other local move (`EntityTransferModule.TeleportAgentWithinRegion` 752)
    /// belongs to the viewer's door. Nor is there a check — the handle compare,
    /// the in-transit and child refusals, the movement freeze and the pending
    /// bound are `teleport_to`'s, and the pin runs none of them on this path:
    /// `osLocalTeleportAgent` (`LSLSystemAPI.cs` 13123-13130) tests its own
    /// presence and its own permission, and `LocalTeleport` moves the presence
    /// with no entity-transfer module behind it. The pending-teleport bound the
    /// circuit keeps for the other door is applied here too, because a script
    /// can call this in a loop and the counter would otherwise grow without
    /// limit; the pin sets no bound and the refusal is silent, as the pin's
    /// every refusal on this path is.
    ///
    /// The flags are the pin's `tpflags` (1962-1964): `ViaLocation`, plus
    /// `IsFlying` when the avatar flies after the 1957-1960 legs. This variant
    /// is sent only when `(flags & 0x1e) != 0` admitted the 1955 gate; the
    /// `else` at 1990-1991 moves the presence and sends nothing, and no spec
    /// goes to the circuit for it.
    RequestLocalTeleport {
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
    },
    /// `World.TeleportClientHome`: the agent's stored home region and position
    /// (`GridUserInfo.HomeRegionID`, `HomePosition`, `HomeLookAt`), resolved
    /// by the region's home source when the circuit takes the command.
    Home,
}

/// Why the frame refused the call. C# answers a null or deleted presence
/// with a silent return (`Scene.cs` 5391-5393, 5439-5441) and `TeleportHome`
/// with `false` (1702-1709); the refusal names the reason instead of
/// throwing, as the workspace's structured-error rule requires, and no packet
/// goes out for any of them — the pin sends none on these paths either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerTeleportRefusal {
    /// The agent holds no presence in this region: `GetScenePresence` answered
    /// null or a deleted presence. Ferroan holds no deleted-presence state —
    /// a departure removes the presence (Q615) — so the map's membership is
    /// both of those legs, and one test carries them.
    NoPresence,
    /// The region installed no sink. A region always does, before logins; the
    /// refusal is the internal mismatch, not a limit, so it reports no limit id.
    NoSender,
    /// The sink did not take the command: the agent's circuit seat is absent
    /// (the viewer never opened, or its serve ended) or its bounded queue is
    /// full. The sink reports the precise cause through its own limit id.
    NotDelivered,
}

/// Queues one server-initiated teleport for an agent. The region points it at
/// the agent's circuit seat, the shape [`super::ParcelSender`] has beside it;
/// `false` means the command was not delivered, and the sink has reported or
/// logged the cause.
pub type ServerTeleportSender = Arc<dyn Fn(Uuid, ServerTeleport) -> bool + Send + Sync>;
