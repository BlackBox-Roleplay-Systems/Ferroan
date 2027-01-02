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
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Data.MySQL/MySQLRegionData.cs
//   Source/OpenSim.Services.Interfaces/IGridService.cs
//   Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateRequestHandler.cs
//   Source/OpenSim.Framework/Constants.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The circuit seat of a server-initiated teleport (Q482c).
//!
//! The pin's `EntityTransferModule` reaches the agent through its
//! `ScenePresence.ControllingClient` (`EntityTransferModule.cs` at Pin10
//! `7dbaf74dd6`: `Teleport` 612-695, `TeleportHome` 1679-1757), so the module
//! sends the `TeleportStart` / `TeleportLocal` / `TeleportFailed` packets and
//! runs the transfer from whatever thread the caller is on. Ferroan splits
//! that: the frame owns the presence check and the landing
//! (`ferroan_scene::server_teleport`), and the circuit — which owns the
//! viewer's socket, task queue and in-transit state — owns the packets and
//! the hop, exactly as it does for the viewer's own `TeleportLocationRequest`.
//!
//! This module is the region-to-circuit leg of that split. The region builds
//! one hub, installs its deliver function as the frame's teleport sink and
//! installs it on the circuit server; every served agent seats itself on the
//! hub when its `UseCircuitCode` opens, the way a chat seat does
//! (`crate::chat`), and the seat's command queue is the only path a
//! server-initiated teleport has to the loop that can send for that viewer.
//! The queue is bounded (`SERVER_TELEPORT_QUEUE`): a full queue drops the
//! command and reports `client.server-teleport-queue`, and an absent seat —
//! one that never opened or whose serve ended — drops it as the pin's null
//! presence leg does, with no packet (`Scene.cs` 5391-5393). The frame's
//! caller carries the refusal either way.
//!
//! `Home` needs one async leg the viewer's request never has: the pin's
//! `TeleportHome` reads the agent's stored home from `GridUserService`
//! (1722-1753) before it calls `Teleport`. [`HomeSource`] is that read; the
//! circuit runs it off the loop — as `begin_hop` runs the transfer — and
//! pushes the answer back onto the same seat.
//!
//! `RegionName` (Q511) and `Landmark` (Q482e) need the same leg for the same
//! reason: the pin's `Scene.RequestTeleportLocation` name overload reads
//! `GridService.GetRegionByName` before it reaches the module (`Scene.cs`
//! 5402-5419), and `EntityTransferModule.RequestTeleportLandmark` reads
//! `GridService.GetRegionByUUID` before it reduces the landmark's position
//! (1643-1668). [`TeleportNameSource`] and [`LandmarkRegionSource`] are those
//! two reads; each runs off the loop and pushes its answer back onto the same
//! seat, and each carries the spec's own destination with it so the resolved
//! teleport is the one the frame queued.
//!
//! Q916 adds two more legs to the same seat, and neither is a
//! `ServerTeleport` spec: `TeleportLandmarkRequest` (65) and
//! `RegionHandleRequest` (309) arrive on the viewer's own circuit and never
//! reach the frame at all, because the pin runs both reads from
//! `LLClientView`'s packet handler (`LLClientView.cs` 10709-10755 and 10822-10826
//! at Pin10 `7dbaf74dd6`) and not from a module subscribed to it.
//! [`LandmarkAssetSource`] is the first of the two reads the landmark handler
//! makes and [`RegionHandleSource`] the only one the second makes; both run off
//! the loop and push their answer back onto the agent's seat, where the serve
//! loop turns it into either a further read — the landmark's destination row,
//! through [`LandmarkRegionSource`] — or a packet.
//!
//! Each of the four reads' outcomes is reduced from a [`Read`] by the function
//! that shares its name, and the four reductions are the pin's own handler
//! branches written out: the null tests, the zero handle at
//! `ServiceThrottleModule.cs` 127, `HomeRegionID.IsZero()` at 1732 and the
//! ceiling this crate adds on the asset body. They live here rather than beside
//! the sources that call them because the dependency runs region to client, and
//! [`crate::lookup_outcome_replay`] feeds the recording's answers through them
//! so that the wire it compares comes out of the code production runs.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ferroan_diag::{Kind, REGION_LANDMARK_ASSET_TEXT_BYTES, refuse};
use ferroan_scene::inventory_edits::LANDMARK_TEXT_BYTES;
use ferroan_scene::landmark_asset::{LandmarkDecode, decode_asset_landmark};
use tokio::sync::mpsc;
use uuid::Uuid;

/// Commands one seat queues (docs/LIMITS.md, `client.server-teleport-queue`).
/// The pin has no queue: `Teleport` and `TeleportHome` run synchronously on
/// the caller's thread, and a second call while one runs answers
/// `SetInTransit`'s refusal. Ferroan's seat decouples the frame's push from
/// the loop's drain, so the queue needs a bound; sixteen is four times the
/// pin's own `llTeleportAgent` burst (`SlTeleportBurst = 4`,
/// `LSLSystemAPI.cs` 4383), which is the most a throttled script layer can
/// have in flight, and the in-transit checks on the loop refuse the rest.
pub const SERVER_TELEPORT_QUEUE: usize = 16;

/// The agent's stored home, as `EntityTransferModule.TeleportHome` resolves
/// it: the home region's handle and the `GridUserInfo.HomePosition` /
/// `HomeLookAt` it passes to `Teleport` (1753-1754).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeInfo {
    pub handle: u64,
    pub position: [f32; 3],
    pub look_at: [f32; 3],
}

/// What the region's home source answered. The three refusals carry the
/// pin's own `SendTeleportFailed` sentences (1728, 1738, 1749), and
/// [`HomeOutcome::Failed`] is a read that never answered: the pin's connectors
/// catch their own exception and return null, so the null **is** the refusal at
/// 1728 or 1749 and the viewer hears that stage's sentence. Which stage failed
/// is the payload, because the two sentences are the pin's and not one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HomeOutcome {
    /// `GetGridUserInfo` and `GetRegionByUUID` both answered (1722-1753).
    Found(HomeInfo),
    /// `GetGridUserInfo` answered null: "Your home region not found" (1728).
    NoUser,
    /// `HomeRegionID.IsZero()`: "Home set not" (1738). The pin's own wording
    /// — the sentence is missing its object — is what the viewer shows, so it
    /// is what Ferroan sends; `docs/TRANQUILLITY_BUGS.md` carries the typo.
    NoHomeSet,
    /// The home region is not on the grid: "Home region not found" (1749).
    NoRegion,
    /// A read never answered. The viewer hears the sentence of the stage that
    /// failed, as it hears the one for that stage's null.
    Failed(HomeFailedRead),
}

/// Which of `EntityTransferModule.TeleportHome`'s two reads failed, and
/// therefore which of the pin's two sentences the viewer hears
/// (`EntityTransferModule.cs` 1722-1750 at Pin10 `7dbaf74dd6`).
///
/// The pin has no variant of this: its connector catches the exception and
/// returns null, and the null falls into the `uinfo == null` test at 1723 or the
/// `regionInfo == null` test at 1743 depending on which read threw. Ferroan
/// keeps the two apart so an outage leaves its own line in the region's log
/// beside the sentence, and the circuit maps each half to the sentence the
/// pin's null reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeFailedRead {
    /// `GridUserServicesConnector.GetGridUserInfo` (1722), whose connector
    /// answers null at `GridUserServicesConnector.cs` 240 and so reaches
    /// "Your home region not found" (1728) — the sentence [`HomeOutcome::NoUser`]
    /// carries.
    UserInfo,
    /// `GridServicesConnector.GetRegionByUUID` (1742), whose connector answers
    /// null at `GridServicesConnector.cs` 248 and so reaches "Home region not
    /// found" (1749) — the sentence [`HomeOutcome::NoRegion`] carries.
    Region,
}

/// The region's read of one agent's stored home: `GridUserServicesConnector`'s
/// `GetGridUserInfo` for the `Home*` fields, then `GridServicesConnector`'s
/// `GetRegionByUUID` for the home region's handle — the two reads
/// `EntityTransferModule.TeleportHome` makes (1722, 1742), which pass
/// `UUID.Zero` as the scope, and the grid store reads as "any scope"
/// (`MySQLRegionData.cs` 147-151 drops the scope filter on a zero scope).
pub trait HomeSource: Send + Sync {
    /// Resolve one agent's home. Runs on the task the circuit spawns for the
    /// command; the boxed future is the shape the workspace's dyn-friendly
    /// async traits keep.
    fn home(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>>;
}

/// What the region's name source answered for a `RegionName` spec (Q511).
/// The pin's `Scene.RequestTeleportLocation` resolves the name before it
/// reaches the module (`Scene.cs` 5402-5417 at Pin10 `7dbaf74dd6`): a region
/// the grid knows answers its handle, a name the grid does not know leaves
/// the handle at zero and the caller sends
/// `SendTeleportFailed("The region '<name>' could not be found.")`, and a
/// connector exception propagates out of the script's own fire-and-forget
/// thread and sends no packet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TeleportNameOutcome {
    /// `GetRegionByName` answered a region: `GridRegion.RegionHandle`, which
    /// `Util.UIntsToLong(RegionLocX, RegionLocY)` packs from the reply's world
    /// location (`IGridService.cs` 496-499).
    Found(u64),
    /// No such region on the grid: the zero handle, and the pin's sentence.
    NotFound,
    /// The lookup itself failed. No packet, as C#'s exception sends none.
    Failed,
}

/// The region's read of one destination region's handle by name:
/// `GridServicesConnector.GetRegionByName` (293-327), the read
/// `Scene.RequestTeleportLocation`'s name overload makes.
///
/// [`HomeSource`] is the same split for the home leg, and for the same
/// reason: the pin runs both lookups synchronously on the caller's thread —
/// the script's, or the `Util.FireAndForget` thread the far `os*` legs hand
/// them to — and Ferroan's frame loop and script thread must not block on
/// HTTP (D6), so the read leaves the circuit's loop and its answer comes back
/// on the same seat.
pub trait TeleportNameSource: Send + Sync {
    /// Resolve one region's handle by name within `scope`. Runs on the task
    /// the circuit spawns for the command; the boxed future is the shape the
    /// workspace's dyn-friendly async traits keep. The two borrows share one
    /// lifetime, spelled out because the return type has two elided candidates
    /// and [`HomeSource::home`]'s single `'_` would not cover both.
    fn region_handle_by_name<'a>(
        &'a self,
        scope: Uuid,
        name: &'a str,
    ) -> Pin<Box<dyn Future<Output = TeleportNameOutcome> + Send + 'a>>;
}

/// The destination a `ServerTeleport::RegionName` spec names beside the name
/// itself (Q511). The read resolves only the handle, so the position, the look
/// and the flags ride back with the answer on the seat's own queue: the
/// resolved teleport is then the one the frame queued, and a second frame call
/// for the same agent cannot substitute its own destination between the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeleportNameDestination {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub flags: u32,
}

/// What the region's landmark source answered for a `Landmark` spec (Q482e).
/// The pin's `EntityTransferModule.RequestTeleportLandmark`
/// (`EntityTransferModule.cs` 1643-1668 at Pin10 `7dbaf74dd6`) reads the
/// destination row before it reduces the landmark's position, so the answer
/// carries the whole row the reduction needs and not the handle alone: a row
/// the grid answers supplies the handle *and* the rectangle
/// (`GridRegion.RegionLocX`/`RegionLocY`/`RegionSizeX`/`RegionSizeY`,
/// `IGridService.cs` 229-248) that `Util.CompareRegionHandles` (1660) reduces
/// against, and the two branches at 1660-1667 differ only in which position
/// they then pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LandmarkRegionOutcome {
    /// `GetRegionByUUID` answered a row: `GridRegion.RegionHandle`, which
    /// `Util.UIntsToLong(RegionLocX, RegionLocY)` packs from the reply's world
    /// location (`IGridService.cs` 496-499), beside that row's world location
    /// and size — the rectangle the landmark's own position is reduced
    /// against, and the destination the reduced teleport addresses.
    Found {
        /// `GridRegion.RegionHandle`: the teleport's destination.
        handle: u64,
        /// `GridRegion.RegionLocX`, packed into `handle`'s high word.
        world_x: u32,
        /// `GridRegion.RegionLocY`, packed into `handle`'s low word.
        world_y: u32,
        /// `GridRegion.RegionSizeX`, the rectangle's exclusive x edge.
        size_x: f32,
        /// `GridRegion.RegionSizeY`, the rectangle's exclusive y edge.
        size_y: f32,
    },
    /// No such region on the grid — `info == null` (1653), which is also what a
    /// row whose cells cannot be read answers — so the pin's
    /// `SendTeleportFailed("Landmark region not found")` (1656), which the
    /// circuit sends as `crate::teleport::LANDMARK_NO_REGION`. The sentence
    /// carries no interpolation, unlike the name leg's.
    ///
    /// A row that answers at world location (0, 0) is **not** this: it packs to
    /// the zero handle and is a destination, because the pin's landmark leg
    /// tests the null row and not the handle (1653 against the name overload's
    /// `regionHandle == 0` at `Scene.cs` 5412). See
    /// `GridLandmarkSource` in `ferroan-region`.
    NotFound,
    /// The lookup itself failed, and the viewer hears the miss's own sentence.
    /// Ferroan's transport failure is the leg the pin's connector catches and
    /// answers null for (`GridServicesConnector.cs` 229-248, the catch at 243),
    /// and in the pin a null is the miss at 1653: `GetRegionByUUID` never lets
    /// an exception out, so the pin sends
    /// `SendTeleportFailed("Landmark region not found")` for an outage exactly
    /// as it does for a grid with no such region. The variant keeps the two
    /// apart for the region's log, and the circuit sends the one sentence both
    /// reach. [`HomeOutcome::Failed`] reads the same way for the home leg's two
    /// reads; [`TeleportNameOutcome::Failed`] is another door's answer and this
    /// reading does not settle it — the name leg answers a script, not the
    /// viewer.
    Failed,
}

/// The region's read of one landmark's destination row:
/// `GridServicesConnector.GetRegionByUUID` (219-249), the read
/// `EntityTransferModule.RequestTeleportLandmark` makes (1652).
///
/// [`LandmarkRegionSource`] is the same split as [`TeleportNameSource`] and
/// [`HomeSource`], and for the same reason: the pin runs the lookup
/// synchronously on the caller's thread — here the viewer's own packet thread,
/// since the module subscribes `RequestTeleportLandmark` to
/// `OnTeleportLandmarkRequest` (`EntityTransferModule.cs` 539) and
/// `HandleTeleportLandmarkRequest` invokes it (`LLClientView.cs` 10754) — and
/// Ferroan's frame loop and circuit loop must not block on HTTP (D6), so the
/// read leaves the circuit's loop and its answer comes back on the same seat.
pub trait LandmarkRegionSource: Send + Sync {
    /// Resolve the destination row of one landmark, named by `region_id`. Runs
    /// on the task the circuit spawns for the command; the boxed future is the
    /// shape the workspace's dyn-friendly async traits keep.
    ///
    /// No `scope` parameter, unlike [`TeleportNameSource::region_handle_by_name`]:
    /// the pin's landmark call passes `UUID.Zero` (1652) rather than
    /// `RegionInfo.ScopeID` as the name leg does (`Scene.cs` 5407), and a zero
    /// scope is "any scope" in the grid store (`MySQLRegionData.cs` 147-151
    /// drops the filter), so the landmark's destination is found on any grid the
    /// region can reach. The implementation passes the null UUID; the client
    /// method underneath takes the scope as a parameter because the grid reads
    /// it.
    fn region_by_uuid(
        &self,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = LandmarkRegionOutcome> + Send + '_>>;
}

/// The destination a `ServerTeleport::Landmark` spec names beside the region
/// identifier it resolves (Q482e). The read answers the row and the row's
/// rectangle, but the reduction at `EntityTransferModule.cs` 1660 takes the
/// *landmark's* own handle and position, not the row's: a landmark whose
/// region has moved since it was written carries a handle the grid no longer
/// answers, and the compare is what decides between the reduced offset (1662)
/// and the landmark's own position (1666). So both ride back on the seat with
/// the answer, and the resolved teleport is then the one the frame queued — a
/// second frame call for the same agent cannot substitute its own destination
/// between the command and the answer, the reason
/// [`TeleportNameDestination`] carries its own three fields.
///
/// `region_id` rides back for the same reason the name leg's does not: nothing
/// on the resolved path reads it, the grid row's handle being the destination.
/// It names the identifier the answer was resolved for, so the seat's own
/// command is self-describing and a future log line or sentence can name the
/// landmark's destination without a second queue.
///
/// No `flags` field, unlike [`TeleportNameDestination`]'s: the spec carries
/// none either, because the pin's two flag bits are the module's and not the
/// caller's — `RequestTeleportLandmark` builds
/// `SetLastToTarget | ViaLandmark` itself at `EntityTransferModule.cs` 1663
/// and 1667 and hands it to `RequestTeleportLocation`, whatever the script
/// that asked for the landmark passed. The circuit adds the pair on the
/// resolved path, the way it adds `SetLastToTarget | ViaHome` for
/// [`ServerTeleportCommand::Resolved`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeleportLandmarkDestination {
    /// `AssetLandmark.RegionID`, the identifier the read resolved.
    pub region_id: Uuid,
    /// `AssetLandmark.RegionHandle`, the first argument to the pin's
    /// `CompareRegionHandles` and **not** the destination.
    pub region_handle: u64,
    /// `AssetLandmark.Position`, the second argument to the same compare and
    /// the position the pin keeps when the compare fails (1666).
    pub position: [f32; 3],
    /// The pin's own `lookAt` parameter (1643), passed to both
    /// `RequestTeleportLocation` calls unchanged (1663, 1667). It is not a
    /// field of the landmark asset: the module's viewer-side caller hands it
    /// `Vector3.Zero` (1640), and the script path hands it the look-at the LSL
    /// call carried (`LSL_Api.cs` 5704 through `Scene.cs` 5472).
    pub look_at: [f32; 3],
}

/// What the region's landmark-asset source answered for one `TeleportLandmarkRequest`
/// (Q916). The pin's viewer route reads the landmark before it reaches the
/// module: `HandleTeleportLandmarkRequest` (`LLClientView.cs` 10709-10755 at
/// Pin10 `7dbaf74dd6`) calls `c.m_assetService.Get(lmid.ToString())` at 10717,
/// falls back to the user's own asset server at 10724, and answers
/// `SendTeleportFailed("Could not find the landmark asset data")` when both come
/// back null (10726-10730). The body then goes through
/// `new AssetLandmark(lma)` in a `try`/`catch` (10735-10745), whose catch sends
/// `SendTeleportFailed("Could not read the landmark asset data")`. This outcome
/// is the first of those two answers and nothing else: it carries the asset's
/// **bytes and no type**, because the pin's viewer route never looks at the
/// asset's type — unlike the script route, whose `llTeleportAgent` landmark leg
/// tests `asset.Type == (sbyte)AssetType.Landmark` (`LSLSystemAPI.cs` 4622) and
/// whose Ferroan sibling `scene_landmark_teleport.rs` carries that test.
#[derive(Clone, Debug)]
pub enum LandmarkAssetOutcome {
    /// The grid's asset service answered the row, its body passed the ceiling
    /// and `AssetLandmark` parsed it: the landmark the asset names, exactly as
    /// `decode_asset_landmark` reads it. The parse happens on the task that ran
    /// the read and not on the serve loop, because the decode is the same
    /// O(body) work the frame's landmark leg bounds under
    /// `region.landmark-text-bytes` and this loop must not pay it either
    /// (`D6`). The landmark carries no look-at, and the look the pin's module
    /// caller hands `RequestTeleportLandmark` is the circuit's to add —
    /// `Vector3.Zero` at `EntityTransferModule.cs` 1640 — so the answer becomes
    /// a [`TeleportLandmarkDestination`] on the resolved path and goes straight
    /// into the destination lookup the pin invokes next (10754).
    Parsed(ferroan_scene::landmark_asset::AssetLandmark),
    /// No such asset — both the region's asset service and the user asset server
    /// answered null, which is the pin's `SendTeleportFailed("Could not find the
    /// landmark asset data")` (10730), sent as `crate::teleport::LANDMARK_NO_ASSET`.
    /// The pin's second leg, `FindAssetInUserAssetServer` (10763-10774), reads
    /// the client's own `AssetServerURI` cap and is **not** ported: a landmark
    /// held on another grid's asset server is the foreign-asset-server part the
    /// Q916 brief defers, and the null this leg answers covers it.
    Missing,
    /// The asset was read and its body refused by `AssetLandmark`: the pin's
    /// `catch` around `new AssetLandmark(lma)` (10735-10745), whose comment
    /// names the three bodies it covers — "empty, cut short or of another
    /// format" — and whose sentence is
    /// `SendTeleportFailed("Could not read the landmark asset data")` (10743),
    /// sent as `crate::teleport::LANDMARK_UNREADABLE`. An empty body is one of
    /// the three: the pin's null check at 10719 is `lma is null` alone, so an
    /// empty `Data` reaches `InternData` and throws there, which Ferroan's
    /// `decode_asset_landmark` answers as `LandmarkDecode::NoRegionId`.
    Unreadable,
    /// The asset was read but its body is past this region's ceiling on the
    /// decode (`region.landmark-asset-text-bytes`). Ferroan's own answer and not
    /// the pin's, which caps nothing and would parse the body; it carries the
    /// same sentence as [`Self::Unreadable`], because from the viewer's side a
    /// body too long to read is a body that could not be read, and the two are
    /// told apart in the limit's readout alone: neither arm writes a log line,
    /// and the viewer hears one sentence for both.
    Oversize,
    /// The read itself failed, and the viewer hears the missing asset's own
    /// sentence. The pin's `AssetService.Get` answers null on a transport
    /// failure — `AssetServicesConnector.Get` (127-140) reaches the asset
    /// through `WebUtil.MakeGetRequest`, which catches `HttpRequestException`,
    /// `InvalidOperationException` and `Exception` at 1635-1659 and returns the
    /// `default` 1586 initialised `deserial` to at 1666 — and a null is the
    /// `lma is null` at 10719, whose sentence is
    /// `SendTeleportFailed("Could not find the landmark asset data")` (10730),
    /// sent as `crate::teleport::LANDMARK_NO_ASSET`. The variant keeps the
    /// outage apart from a null the grid actually answered, for the region's log
    /// and not for the wire: the viewer hears one sentence for both, as
    /// [`LandmarkRegionOutcome::Failed`] and [`HomeOutcome::Failed`] do for
    /// theirs.
    Failed,
}

/// The region's read of one landmark asset by identifier: the
/// `m_assetService.Get` of `HandleTeleportLandmarkRequest` (10717).
///
/// The same split as [`LandmarkRegionSource`] and for the same reason. The pin
/// runs this lookup synchronously on the viewer's own packet thread, and
/// Ferroan's circuit loop must not block on HTTP (D6), so the read leaves the
/// loop and its answer comes back on the same seat.
pub trait LandmarkAssetSource: Send + Sync {
    /// Read the asset named by `landmark_id`. Runs on the task the circuit
    /// spawns for the request; the boxed future is the shape the workspace's
    /// dyn-friendly async traits keep.
    fn landmark_asset(
        &self,
        landmark_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = LandmarkAssetOutcome> + Send + '_>>;
}

/// What the region's region-handle source answered for one
/// `RegionHandleRequest` (Q916). The pin's handler is
/// `ServiceThrottleModule.OnRegionHandleRequest`
/// (`ServiceThrottleModule.cs` 107-134 at Pin10 `7dbaf74dd6`), which queues a
/// job on its processor engine and inside it reads
/// `m_scenes[0].GridService.GetRegionByUUID(UUID.Zero, regionID)` at 125 and
/// sends `SendRegionHandle(regionID, r.RegionHandle)` at 128 **only** when the
/// client is still active, the row is not null and its `RegionHandle` is not
/// zero. Everything else — a missing row, a zero handle, a shutting-down scene,
/// an inactive client — sends nothing at all, so this outcome's `NotFound` is
/// both of the pin's silent answers and the circuit sends no packet for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RegionHandleOutcome {
    /// The row answered with a non-zero `GridRegion.RegionHandle`, which is
    /// what `RegionIDAndHandleReply.ReplyBlock.RegionHandle` carries.
    Found(u64),
    /// No row, or a row whose handle is zero (127): the pin sends nothing.
    NotFound,
    /// The lookup itself failed, and this leg sends nothing — because the pin
    /// sends nothing here, and **not** because its siblings do. Three of the four
    /// other doors on this seat answer a failed read with the miss's own
    /// sentence: [`LandmarkRegionOutcome`] sends 1656's, [`LandmarkAssetOutcome`]
    /// 10730's and [`HomeOutcome`] 1723's or 1743's, each because the pin's
    /// connector collapses the outage into a null that the line behind it turns
    /// into a `SendTeleportFailed`. This leg's line sends no such sentence:
    /// `GetRegionByUUID` never lets an exception out either, so a connector
    /// failure is a null row at `ServiceThrottleModule.cs` 125 exactly as a
    /// missing region is, and a null takes the test at 127 and never reaches the
    /// `SendRegionHandle` at 128. The variant keeps the outage apart from a grid
    /// with no such region for the region's log, and
    /// `teleport_region_handle_resolved` sends one silence for both. The one
    /// sibling that still answers silence is [`TeleportNameOutcome::Failed`],
    /// and for a different reason: that leg answers a script and not the viewer.
    Failed,
}

/// The region's read of one region's handle by identifier: the
/// `GetRegionByUUID(UUID.Zero, regionID)` of `ServiceThrottleModule` (125).
///
/// [`RegionHandleSource`] is the same split as [`LandmarkRegionSource`], with
/// one difference worth naming: the two read the *same* grid row through the
/// same connector call, and they are still separate traits, because they answer
/// different questions with different bounds — this one answers a handle for a
/// viewer that is about to show or use a landmark, and the other answers a whole
/// row for a teleport already under way. Sharing one trait would tie the two
/// doors' in-flight limits together.
pub trait RegionHandleSource: Send + Sync {
    /// Read the handle of the region named by `region_id`, at `scope`. Runs on
    /// the task the circuit spawns for the request; the boxed future is the
    /// shape the workspace's dyn-friendly async traits keep.
    fn region_handle(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = RegionHandleOutcome> + Send + '_>>;
}

// ---------------------------------------------------------------------------
// The answers, and the reduction each of the four reads performs on its own
// ---------------------------------------------------------------------------
//
// [`LandmarkAssetSource`], [`LandmarkRegionSource`], [`RegionHandleSource`] and
// [`HomeSource`] are four reads the pin runs inside its own handler, and each
// handler reduces what the read answered before the viewer hears anything:
// `HandleTeleportLandmarkRequest` 10717-10745 for the asset,
// `RequestTeleportLandmark` 1652-1667 for the destination row,
// `OnRegionHandleRequest` 125-128 for the map door and `TeleportHome`
// 1722-1750 for the home leg, all at Pin10 `7dbaf74dd6`.
//
// [`TeleportNameSource`] is a fifth and is not one of them: it answers a script
// and not the viewer (`Scene.RequestTeleportLocation` 5402-5417), it refuses
// the zero handle the pin's own name overload tests at 5411 rather than a
// connector's null, and no row of the recording drives it, so its reduction
// stays in `ferroan-region` beside the only source that makes it.
//
// The reductions live here and not beside the sources that call them because
// the dependency runs region to client, so a decision shared between the two
// can only sit on this side. Q949's review is what made the sharing necessary:
// [`crate::lookup_outcome_replay`] answers every leg from
// `fixtures/landmark/round.json` and feeds the answer through **these**
// functions, so the wire it compares comes out of the code production runs. A
// guard written twice — one in each crate — lets the replay stay green while
// the production source answers something else: the zero-handle guard of
// `ServiceThrottleModule.cs` 127, deleted from `ferroan-region`, reddened the
// region's own test and not one of the replay's.
//
// [`crate::lookup_outcome_replay`]'s stubs still hold two things production
// does not, and both are the pin's and not the port's: the second asset leg,
// `FindAssetInUserAssetServer` (10763-10780), which the stub answers because the
// recording arranges it and [`LandmarkAssetSource`] carries no uri, and the
// exception a throwing leg leaves, which the stub raises inside the read's own
// task because the pin's exception leaves the handler. Each is disclosed where
// the stub holds it, and the row it costs is reported by the replay's own
// divergence table.

/// One service read's answer, in the single shape all four legs take it: a
/// value the service answered, the connector's null, or a read that never
/// answered.
///
/// The three are the pin's own two and Ferroan's one. C#'s connectors catch
/// their own exception and return null — `GridServicesConnector.cs` 229-248 and
/// `AssetServicesConnector.cs` 127-140 — so from the handler's side an outage
/// **is** a null, and [`Read::Outage`] is the half the handler cannot see: the
/// region's own read, which knows the difference and logs it. The viewer hears
/// one answer for the two, which is what each outcome variant's own docs name,
/// and the distinction is the region's log alone.
#[derive(Clone, Debug)]
pub enum Read<T> {
    /// The service answered.
    Answered(T),
    /// The service answered null: the connector's `return null`, which the
    /// pin's four tests all read — `lma is null` at 10719, `info == null` at
    /// 1653, `r == null` at `ServiceThrottleModule.cs` 127 and `uinfo == null`
    /// at 1723.
    Null,
    /// The read never answered, and the text its own error carries for the
    /// region's log. The pin's connector would have caught it into a
    /// [`Read::Null`].
    Outage(String),
}

impl<T, E> From<Result<Option<T>, E>> for Read<T>
where
    E: std::fmt::Display,
{
    fn from(result: Result<Option<T>, E>) -> Self {
        match result {
            Ok(Some(value)) => Self::Answered(value),
            Ok(None) => Self::Null,
            Err(error) => Self::Outage(error.to_string()),
        }
    }
}

/// One grid row, as the two landmark legs and the home leg read it: the handle
/// `GridRegion.RegionHandle` derives from the row's world location
/// (`Util.UIntsToLong(RegionLocX, RegionLocY)`, `IGridService.cs` 496-499),
/// beside the rectangle `Util.CompareRegionHandles` reduces the landmark's own
/// position against (`EntityTransferModule.cs` 1660-1663).
///
/// The rectangle is not decoration: `landmark-offset-not-position` is the row
/// that turns it apart, a 512 m row whose asset handle sits 128 m east of it,
/// and a stub that answers zeros makes the compare refuse and the landmark's own
/// position ride through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridRow {
    /// `GridRegion.RegionID`.
    pub region_id: Uuid,
    /// The derived handle, which is the teleport's destination.
    pub handle: u64,
    /// `GridRegion.RegionLocX`, packed into the handle's high word.
    pub world_x: u32,
    /// `GridRegion.RegionLocY`, packed into the handle's low word.
    pub world_y: u32,
    /// `GridRegion.RegionSizeX`, the rectangle's exclusive x edge.
    pub size_x: f32,
    /// `GridRegion.RegionSizeY`, the rectangle's exclusive y edge.
    pub size_y: f32,
}

/// One `GridUserInfo`'s `Home*` fields, as `TeleportHome` reads them (1722,
/// 1753-1754): the home region's identifier and the position and look the
/// teleport is handed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeUser {
    /// `GridUserInfo.HomeRegionID`, the identifier the second read asks about.
    pub region_id: Uuid,
    /// `GridUserInfo.HomePosition`.
    pub position: [f32; 3],
    /// `GridUserInfo.HomeLookAt`.
    pub look_at: [f32; 3],
}

/// `LLClientView.HandleTeleportLandmarkRequest`'s reduction of one asset read
/// (10717-10745 at Pin10 `7dbaf74dd6`).
///
/// A null is [`LandmarkAssetOutcome::Missing`] because 10719 tests `lma is null`
/// and nothing else; an outage is [`LandmarkAssetOutcome::Failed`] because the
/// pin's connector collapses it into that null and the viewer hears 10730's
/// sentence for either; a body past [`LANDMARK_TEXT_BYTES`] is
/// [`LandmarkAssetOutcome::Oversize`] and reports under its own limit id, which
/// is Ferroan's bound and not the pin's; and a body `AssetLandmark` refuses is
/// [`LandmarkAssetOutcome::Unreadable`] because 10735-10745 catches the
/// exception that walk throws.
///
/// The asset service's own null and the one `FindAssetInUserAssetServer`
/// answers are two reads and one reduction, and the second leg is **not** here:
/// it is the pin's, it turns on the client's own `AssetServerURI` cap, and
/// [`LandmarkAssetSource`] carries no uri. See the module section above.
pub fn landmark_asset_outcome(landmark_id: Uuid, answer: Read<Vec<u8>>) -> LandmarkAssetOutcome {
    match answer {
        Read::Answered(data) => {
            // Ferroan's own ceiling, and the only bound on this leg the pin has
            // no counterpart for: the transport caps the body at
            // `asset.remote-body` (16 MiB) and this caps the work the read's own
            // task then does with it, because sixteen of those tasks may run at
            // once (`client.server-teleport-landmark-asset-reads`). The script
            // route carries the same ceiling under `region.landmark-text-bytes`
            // and for the same reason, on the frame thread.
            if data.len() > LANDMARK_TEXT_BYTES {
                refuse(
                    REGION_LANDMARK_ASSET_TEXT_BYTES,
                    Kind::Hard,
                    LANDMARK_TEXT_BYTES as u64,
                    data.len() as u64,
                    "landmark asset",
                );
                return LandmarkAssetOutcome::Oversize;
            }
            // `new AssetLandmark(lma)` (10737) and the `FormatException` its
            // constructor's walk throws (10739-10745), through the same decode
            // Q482e's script route uses. Both refusals are the pin's one
            // `catch`, so the viewer hears one sentence for either and the
            // variant names which for the log the pin writes at 10742.
            let decoded = decode_asset_landmark(&data);
            match decoded {
                LandmarkDecode::Parsed(landmark) => LandmarkAssetOutcome::Parsed(landmark),
                LandmarkDecode::NoRegionId | LandmarkDecode::NoLocalPos => {
                    // A body that is an asset and not a landmark: empty, cut
                    // short or of another format. The pin's `LogWarning` at
                    // 10742 carries the exception's message; the walk's two
                    // refusals name which field was missing instead, which is
                    // what an operator can act on.
                    tracing::warn!(
                        landmark_id = %landmark_id,
                        bytes = data.len(),
                        reason = if matches!(decoded, LandmarkDecode::NoRegionId) {
                            "no region id"
                        } else {
                            "no local position"
                        },
                        "grid landmark asset could not be read"
                    );
                    LandmarkAssetOutcome::Unreadable
                }
            }
        }
        // `c.m_assetService.Get(lmid.ToString())` (10717). `AssetClient::
        // get_asset` keeps the service's null out of the asset's own empty
        // body — `Ok(None)` is the null answer and `Ok(Some(data))` an asset
        // whose `Data` may be null or empty — which is the split this door
        // needs, because the pin's null test (10719) is `lma is null` alone and
        // an empty body reaches `AssetLandmark` and throws there
        // (`AssetLandmark.cs` 66-68 decodes a null `Data` as the empty text, so
        // the walk finds no `region_id` and throws at 109-110). The viewer's
        // route reaches no type test, unlike `llTeleportAgent`'s landmark leg
        // (`LSLSystemAPI.cs` 4622), so the asset's own type is not read here
        // either.
        //
        // At the pin this null carries two causes and the wire cannot tell them
        // apart: `AssetServicesConnector.Get` (127-140) reaches the asset
        // through `WebUtil.MakeGetRequest`, whose three catches (1635-1659)
        // leave `deserial` at the `default` 1586 gave it and return it at 1666,
        // so an outage is the same null as an absent row. Ferroan splits them —
        // [`Read::Outage`] is the outage — and the circuit sends 10730's
        // sentence for both, so what tells them apart for an operator is this
        // line and the one below, and the pin's own `LogWarning` at 10729 names
        // the identifier the same way.
        Read::Null => {
            tracing::warn!(landmark_id = %landmark_id, "grid landmark asset not found");
            LandmarkAssetOutcome::Missing
        }
        // The connector's own answer for an outage, an invalid document or a
        // body past `asset.remote-body`, collapsed as
        // `SynchronousRestObjectRequester.MakeGetRequest` collapses them
        // (`InventoryAccessModule.cs` 953-975 at Pin10 records the same
        // reading). [`LandmarkAssetOutcome::Failed`] keeps an outage apart from
        // an absent asset for this log and not for the wire.
        Read::Outage(error) => {
            tracing::warn!(
                landmark_id = %landmark_id,
                "grid landmark asset read failed: {error}"
            );
            LandmarkAssetOutcome::Failed
        }
    }
}

/// `EntityTransferModule.RequestTeleportLandmark`'s reduction of one
/// destination row (1652-1667 at Pin10 `7dbaf74dd6`).
///
/// `info == null` (1653) is [`LandmarkRegionOutcome::NotFound`] and the viewer
/// hears 1656's `SendTeleportFailed("Landmark region not found")`, which an
/// outage reaches too because the pin's connector catches its own exception and
/// answers null (`GridServicesConnector.cs` 229-248, the catch at 243). A row
/// that answered is [`LandmarkRegionOutcome::Found`] carrying the handle the
/// teleport goes to **and** the rectangle the landmark's own position is reduced
/// against, because the reduction at 1660 reads both and the two branches at
/// 1660-1667 differ only in which position they then pass.
///
/// Unlike [`region_handle_outcome`]'s leg, a row at world location (0, 0) is
/// **not** refused here: the pin's landmark leg tests the null row and not the
/// handle (1653 against `Scene.cs` 5412's name overload).
pub fn landmark_region_outcome(region_id: Uuid, answer: Read<GridRow>) -> LandmarkRegionOutcome {
    match answer {
        Read::Answered(row) => LandmarkRegionOutcome::Found {
            handle: row.handle,
            world_x: row.world_x,
            world_y: row.world_y,
            size_x: row.size_x,
            size_y: row.size_y,
        },
        Read::Null => LandmarkRegionOutcome::NotFound,
        Read::Outage(error) => {
            tracing::warn!(region_id = %region_id, "grid landmark region read failed: {error}");
            LandmarkRegionOutcome::Failed
        }
    }
}

/// `ServiceThrottleModule.OnRegionHandleRequest`'s reduction of one row's
/// handle (`ServiceThrottleModule.cs` 125-128 at Pin10 `7dbaf74dd6`).
///
/// The handler reads `m_scenes[0].GridService.GetRegionByUUID(UUID.Zero,
/// regionID)` at 125 and sends `SendRegionHandle(regionID, r.RegionHandle)` at
/// 128 **only** when the client is still active, the row is not null and its
/// `RegionHandle` is not zero. Everything else sends nothing, so
/// [`RegionHandleOutcome::NotFound`] is all three of the pin's silent answers.
///
/// The zero test is the second half of 127 and not a Ferroan addition: a handle
/// is derived from the row's world location, so a row that answered with zero is
/// a region at the world origin and its destination is nowhere.
pub fn region_handle_outcome(region_id: Uuid, answer: Read<u64>) -> RegionHandleOutcome {
    match answer {
        Read::Answered(0) => RegionHandleOutcome::NotFound,
        Read::Answered(region_handle) => RegionHandleOutcome::Found(region_handle),
        // The connector's null for a region the grid does not know, an empty
        // reply or a cell that throws (`GridServicesConnector.cs` 229-248),
        // which `OnRegionHandleRequest` reads as `r == null` at 127 and sends
        // nothing for.
        Read::Null => RegionHandleOutcome::NotFound,
        Read::Outage(error) => {
            tracing::warn!(region_id = %region_id, "grid region handle read failed: {error}");
            RegionHandleOutcome::Failed
        }
    }
}

/// `EntityTransferModule.TeleportHome`'s two reads (1722, 1742 at Pin10
/// `7dbaf74dd6`) and the pin's three tests between them, in the pin's order.
///
/// The second read is a function and not an answer because the pin reaches it
/// only when the first answered a row whose `HomeRegionID` is not nil, and its
/// argument is that id: `uinfo == null` (1723) is
/// [`HomeOutcome::NoUser`], `HomeRegionID.IsZero()` (1732) is
/// [`HomeOutcome::NoHomeSet`] — the pin's own missing-object sentence, kept
/// verbatim — and `regionInfo == null` (1743) is [`HomeOutcome::NoRegion`]. An
/// outage is the null the pin's connector answers for the read that failed, so
/// [`HomeOutcome::Failed`] names which read and the circuit sends that stage's
/// own sentence.
pub async fn home_outcome<U, V, F>(agent: Uuid, user: U, region: V) -> HomeOutcome
where
    U: Future<Output = Read<HomeUser>> + Send,
    V: FnOnce(Uuid) -> F + Send,
    F: Future<Output = Read<u64>> + Send,
{
    let info = match user.await {
        Read::Answered(info) => info,
        Read::Null => return HomeOutcome::NoUser,
        // The connector's exception surfaces where the script engine logs it in
        // C#, so name the agent and the read here too; the outcome names the
        // read that failed, and the pin's own null for it is `uinfo == null`
        // (1723).
        Read::Outage(error) => {
            tracing::warn!(agent = %agent, "grid user home read failed: {error}");
            return HomeOutcome::Failed(HomeFailedRead::UserInfo);
        }
    };
    if info.region_id.is_nil() {
        return HomeOutcome::NoHomeSet;
    }
    match region(info.region_id).await {
        Read::Answered(handle) => HomeOutcome::Found(HomeInfo {
            handle,
            position: info.position,
            look_at: info.look_at,
        }),
        // `regionInfo == null` (1743-1750).
        Read::Null => HomeOutcome::NoRegion,
        Read::Outage(error) => {
            tracing::warn!(
                agent = %agent,
                region = %info.region_id,
                "grid region-handle read failed: {error}"
            );
            // The same reading one read later: the pin's null for it is
            // `regionInfo == null` (1743).
            HomeOutcome::Failed(HomeFailedRead::Region)
        }
    }
}

/// One command on a seat's queue.
#[derive(Clone, Debug)]
pub enum ServerTeleportCommand {
    /// The spec the frame queued (`ferroan_scene::ServerTeleport`).
    Request(ferroan_scene::ServerTeleport),
    /// The home resolution the circuit's task pushed back.
    Resolved(HomeOutcome),
    /// The name resolution the circuit's task pushed back (Q511): the name it
    /// resolved — the failure sentence interpolates it — the destination the
    /// spec named, and the answer.
    NameResolved {
        /// The destination's name.
        name: Box<str>,
        /// The position, look and flags the spec carried.
        destination: TeleportNameDestination,
        /// What the grid answered.
        outcome: TeleportNameOutcome,
    },
    /// The landmark resolution the circuit's task pushed back (Q482e): the
    /// destination the spec named — its own handle and position beside the
    /// region identifier — and the answer. The two ride together because the
    /// reduction at `EntityTransferModule.cs` 1660 reads the landmark's own
    /// handle and position against the row the answer carries.
    LandmarkResolved {
        /// The region identifier and the landmark's own handle, position and
        /// look the spec carried. The flags are not among them: the pin's two
        /// are the module's, added on the resolved path (1663, 1667).
        destination: TeleportLandmarkDestination,
        /// What the grid answered.
        outcome: LandmarkRegionOutcome,
    },
    /// The landmark asset read the circuit's task pushed back for one
    /// `TeleportLandmarkRequest` (Q916), and the answer.
    ///
    /// No identifier rides back, unlike [`ServerTeleportCommand::NameResolved`]'s
    /// name: the pin's two asset sentences carry no interpolation (10730, 10743)
    /// and the name it does send is the identifier's own log line (10729, 10742)
    /// — which this crate has no writer for. A field nothing reads would be
    /// dead weight on every queued command, so it comes back with a logger.
    LandmarkAssetResolved(LandmarkAssetOutcome),
    /// The region-handle read the circuit's task pushed back for one
    /// `RegionHandleRequest` (Q916): the identifier the viewer asked about and
    /// the answer. Both ride back for the same reason the landmark's does, and
    /// the identifier is what `RegionIDAndHandleReply.ReplyBlock.RegionID`
    /// echoes — the pin passes its own `regionID` parameter to
    /// `SendRegionHandle` (`ServiceThrottleModule.cs` 128) rather than reading
    /// it back off the row, because the row may answer null.
    RegionHandleResolved {
        /// `RegionHandleRequest.RequestBlock.RegionID`, the row that was read.
        region_id: Uuid,
        /// What the grid answered.
        outcome: RegionHandleOutcome,
    },
    /// A caller's pre-start `TeleportStart` (Q663): the packet the pin's
    /// estate handler sends to the prey's own client **before**
    /// `TeleportClientHome` (`EstateRequestHandler.cs` 162 and 196 at Pin10
    /// `7dbaf74dd6`, `SendTeleportStart(16)` — `TeleportFlags.ViaLocation`,
    /// `Constants.cs` 109-149). D250 leaves the pre-start with the caller:
    /// the door carries the teleport, and the caller's own pre-start packet
    /// rides the same seat queue so the per-viewer order is the pin's — 16
    /// first, then whatever the home resolution answers. The flags travel as
    /// the caller passed them; this arm sends no checks of its own, because
    /// the pin's `SendTeleportStart` is a queue-and-send with none, and the
    /// caller's gate ran before the command was queued.
    PreStart(u32),
}

#[derive(Clone)]
struct Seat {
    generation: u64,
    tx: mpsc::Sender<ServerTeleportCommand>,
}

struct Hub {
    seats: Mutex<Arc<HashMap<Uuid, Seat>>>,
    next_generation: AtomicU64,
}

/// The region's seats, one per served agent, keyed by agent id. Cloning shares
/// the map; the circuit server holds one and the frame's sink holds another.
#[derive(Clone)]
pub struct ServerTeleportHub {
    hub: Arc<Hub>,
}

impl Default for ServerTeleportHub {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerTeleportHub {
    /// An empty hub.
    pub fn new() -> Self {
        Self {
            hub: Arc::new(Hub {
                seats: Mutex::default(),
                next_generation: AtomicU64::new(1),
            }),
        }
    }

    /// Queue one spec for the agent's seat. `false` means the seat is absent
    /// or its queue is full; the full case reports the limit, and the absent
    /// case is the viewer that never opened (or one whose serve ended), which
    /// C# answers with a silent return — `GetScenePresence`'s null leg has no
    /// packet either (`Scene.cs` 5391-5393).
    pub fn deliver(&self, agent: Uuid, spec: ferroan_scene::ServerTeleport) -> bool {
        self.queue(agent, ServerTeleportCommand::Request(spec))
    }

    /// Queue a caller's pre-start `TeleportStart` for the agent's seat (Q663),
    /// with the same absence and full-queue answers as [`Self::deliver`]: the
    /// estate handler's `SendTeleportStart(16)`
    /// (`EstateRequestHandler.cs` 162 and 196 at Pin10
    /// `7dbaf74dd6`) is a packet like any other on this seat, and the queue's
    /// bound covers it the same way — D250's `client.server-teleport-queue`
    /// row bounds the seat's commands, and a pre-start is one.
    pub fn deliver_pre_start(&self, agent: Uuid, flags: u32) -> bool {
        self.queue(agent, ServerTeleportCommand::PreStart(flags))
    }

    /// One command onto the agent's seat, shared by [`Self::deliver`] and
    /// [`Self::deliver_pre_start`] so the two answer identically.
    fn queue(&self, agent: Uuid, command: ServerTeleportCommand) -> bool {
        let seats = self
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let Some(seat) = seats.get(&agent) else {
            return false;
        };
        match seat.tx.try_send(command) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                ferroan_diag::drop_bound(
                    ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                    ferroan_diag::Kind::Hard,
                    SERVER_TELEPORT_QUEUE as u64,
                    SERVER_TELEPORT_QUEUE as u64 + 1,
                    "server teleport",
                );
                false
            }
            // Defensive: unreachable while the seat's own ordering holds.
            // `queue` sends under the hub's mutex, and the seat drops its
            // guard — which removes the registration under that same mutex —
            // before its receiver, so a sender that finds a seat in the map
            // always finds a live receiver. The reachable absence is the
            // branch above, the pin's silent null leg; this arm answers the
            // same `false`, and the frame's caller carries the refusal either
            // way (no command vanishes without the caller holding it).
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }

    pub(crate) fn seat(&self, agent: Uuid) -> ServerTeleportSeat {
        let (tx, rx) = mpsc::channel(SERVER_TELEPORT_QUEUE);
        let generation = self.hub.next_generation.fetch_add(1, Ordering::Relaxed);
        let mut seats = self
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        Arc::make_mut(&mut seats).insert(
            agent,
            Seat {
                generation,
                tx: tx.clone(),
            },
        );
        ServerTeleportSeat {
            _guard: SeatGuard {
                hub: self.clone(),
                agent,
                generation,
            },
            rx,
            tx,
        }
    }
}

/// One agent's seat, held by its circuit serve. Dropping it — the serve
/// ending, a replacement login seating over it — removes only this
/// registration, the way a chat seat's guard does.
pub struct ServerTeleportSeat {
    _guard: SeatGuard,
    pub(crate) rx: mpsc::Receiver<ServerTeleportCommand>,
    /// The loop's own sender, so a spawned home resolution can push its answer
    /// back onto this seat's queue.
    tx: mpsc::Sender<ServerTeleportCommand>,
}

impl ServerTeleportSeat {
    /// A sender for the seat's queue, for a task the loop spawns for the
    /// agent. `try_send` on it is the bounded push-back.
    pub(crate) fn sender(&self) -> mpsc::Sender<ServerTeleportCommand> {
        self.tx.clone()
    }
}

struct SeatGuard {
    hub: ServerTeleportHub,
    agent: Uuid,
    generation: u64,
}

impl Drop for SeatGuard {
    fn drop(&mut self) {
        let mut seats = self
            .hub
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if seats
            .get(&self.agent)
            .is_some_and(|seat| seat.generation == self.generation)
        {
            Arc::make_mut(&mut seats).remove(&self.agent);
        }
    }
}

/// Serialises the tests in this crate's two modules that fire or read
/// `client.server-teleport-queue`'s counter: the metrics string is
/// process-wide, and a parallel test's drop would land inside another's
/// window. `a_full_queue_drops_and_reports` and
/// `the_home_door_pushback_tells_full_from_ended_seat` hold it. The lock
/// is an async mutex because the door test holds its guard across awaits;
/// tokio's constructor is not const, so it sits behind a `LazyLock` — the
/// shape the region's own metric serialisers in `groups.rs` and
/// `iar_drive.rs` use.
#[cfg(test)]
pub(crate) static TELEPORT_METRICS: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ferroan_scene::ServerTeleport {
        ferroan_scene::ServerTeleport::Home
    }

    #[test]
    fn a_seat_receives_what_the_hub_delivers() {
        let hub = ServerTeleportHub::new();
        let agent = Uuid::from_u128(7);
        let mut seat = hub.seat(agent);
        assert!(hub.deliver(agent, spec()));
        let command = seat.rx.try_recv().unwrap();
        assert!(matches!(
            command,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home)
        ));
    }

    #[test]
    fn an_absent_seat_delivers_nothing() {
        let hub = ServerTeleportHub::new();
        assert!(!hub.deliver(Uuid::from_u128(8), spec()));
    }

    #[test]
    fn a_full_queue_drops_and_reports() {
        let _hold = TELEPORT_METRICS.blocking_lock();
        let hub = ServerTeleportHub::new();
        let agent = Uuid::from_u128(9);
        let seat = hub.seat(agent);
        for _ in 0..SERVER_TELEPORT_QUEUE {
            assert!(hub.deliver(agent, spec()));
        }
        assert!(!hub.deliver(agent, spec()));
        drop(seat);
    }

    #[test]
    fn dropping_the_seat_removes_only_its_own_generation() {
        let hub = ServerTeleportHub::new();
        let agent = Uuid::from_u128(10);
        let first = hub.seat(agent);
        let mut second = hub.seat(agent);
        drop(first);
        // The replacement seat is still there.
        assert!(hub.deliver(agent, spec()));
        assert!(second.rx.try_recv().is_ok());
        drop(second);
        assert!(!hub.deliver(agent, spec()));
    }
}
