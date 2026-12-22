// Copyright (c) 2026 Ferroan contributors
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
#[derive(Clone, Copy, Debug, PartialEq)]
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
