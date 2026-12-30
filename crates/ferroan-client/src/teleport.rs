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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleTeleportLocationRequest, SendLocalTeleport, SendTeleportStart,
//      SendTeleportFailed)
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//     (Teleport, TeleportHome, RequestTeleportLandmark)
//   Source/OpenSim.Framework/Util.cs (CompareRegionHandles, RegionHandleToWorldLoc)
//   Source/OpenSim.Framework/RegionInfo.cs (DefaultLandingPoint)
//   KanikaBreed/OpenSim-Tranquillity @ 1d7abb8337a477842fe1d7dd84beffe389ee52ac
// The TeleportHome flags and refusal sentences are rechecked at
//   7dbaf74dd6d4c520d31875b7e37a31fade29323a (EntityTransferModule.cs
//   1716-1753, Constants.cs 109-149). The landmark leg's flags and its
//   "Landmark region not found" sentence are rechecked at the same revision
//   (EntityTransferModule.cs 1643-1668, Constants.cs 109-149).
// SendLocalTeleport's task-queue ordering is f6cc9597ad. The circuit owns that
// queue. A destination outside this region starts the circuit's source hop
// when one is installed, and otherwise sends `Could not process the teleport`.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! One teleport that stays inside this region.
//!
//! `HandleTeleportLocationRequest` always asks for `TeleportFlags.ViaLocation`.
//! The circuit decides whether the destination is this region and forwards
//! it. The frame (`ferroan-scene`) applies the `TeleportAgentWithinRegion`
//! landing and adds `IsFlying`; it is the only copy of that rule. A circuit
//! with no scene answers `Could not process the teleport`. `TeleportLocal`
//! uses location id 2. A destination outside this region is a source hop
//! when the circuit has one installed. With none installed, the viewer gets
//! `Could not process the teleport`.

use std::sync::{Arc, Mutex};

use ferroan_protocol::msgs::{
    RegionIDAndHandleReply, TeleportFailed, TeleportLocal, TeleportStart,
    region_id_and_handle_reply, teleport_local,
};
use ferroan_protocol::str_field;
use glam::Vec3;
use uuid::Uuid;

/// `TeleportFlags.SetLastToTarget` (`Constants.cs` 116): the home and landmark
/// entries pass it with their `Via*` bit, and the viewer's own request does
/// not.
pub const SET_LAST_TO_TARGET: u32 = 1 << 1;
/// `TeleportFlags.ViaLandmark` (`Constants.cs` 120 at Pin10
/// `7dbaf74dd6`): the landmark leg passes it with [`SET_LAST_TO_TARGET`]
/// (`EntityTransferModule.cs` 1663 and 1667), the pair the pin's own
/// `RequestTeleportLandmark` builds and nothing else does.
pub const VIA_LANDMARK: u32 = 1 << 3;
/// `TeleportFlags.ViaLocation` (`Constants.cs` 122): the estate handler's
/// pre-start passes this value as the bare literal 16
/// (`EstateRequestHandler.cs` 162 and 196), and the pin's
/// `LLClientView.SendTeleportStart` (2303) writes it to `Info.TeleportFlags`
/// unchanged. `fixtures/estate-handler/teleport-flags.json` measures the
/// member out of the pin's compiled enum, so the number is recorded rather
/// than read off a comment.
pub const VIA_LOCATION: u32 = 1 << 4;
/// `TeleportFlags.ViaHome`.
pub const VIA_HOME: u32 = 1 << 5;
/// `TeleportFlags.Godlike`.
pub const GODLIKE: u32 = 1 << 9;
/// `TeleportFlags.IsFlying` (`Constants.cs` 140, measured by the same
/// recording).
pub const IS_FLYING: u32 = 1 << 13;
/// `LLClientView.SendLocalTeleport` writes this location id.
pub const LOCATION_ID: u32 = 2;
/// `RegionInfo.DefaultLandingPoint` field initializer.
#[cfg(test)]
const DEFAULT_LANDING: [f32; 3] = [128.0, 128.0, 30.0];

pub const FAIL_PROCESS: &str = "Could not process the teleport";
pub const FAIL_FROZEN: &str = "You are frozen";
/// `SetInTransit` refused a second teleport. Also used when the task queue
/// already holds the maximum number of unsent local teleport replies.
pub const FAIL_INCOMPLETE: &str = "Previous teleport process incomplete.  Please retry shortly.";
/// A child agent is only a copy. The avatar is in its root region.
pub const FAIL_CHILD: &str = "You are not in this region. Please try again in a moment.";
/// `EntityTransferModule.TeleportHome`'s in-transit refusal (1716), its own
/// sentence rather than [`FAIL_INCOMPLETE`]'s.
pub const HOME_IN_TRANSIT: &str = "Already processing a teleport";
/// `TeleportHome`'s missing-`GridUserInfo` refusal (1728).
pub const HOME_NO_USER: &str = "Your home region not found";
/// `TeleportHome`'s unset-home refusal (1738). The pin's sentence is missing
/// its object — "Home set not" — and the viewer shows it verbatim, so this
/// sends it verbatim; `docs/TRANQUILLITY_BUGS.md` carries the typo.
pub const HOME_NO_HOME_SET: &str = "Home set not";
/// `TeleportHome`'s unknown-home-region refusal (1749).
pub const HOME_NO_REGION: &str = "Home region not found";
/// `RequestTeleportLandmark`'s unknown-destination refusal (Q482e):
/// `remoteClient.SendTeleportFailed("Landmark region not found")`
/// (`EntityTransferModule.cs` 1656 at Pin10 `7dbaf74dd6`), sent when
/// `GridService.GetRegionByUUID(UUID.Zero, lm.RegionID)` (1652) answers null.
/// The sentence is the pin's own and carries no interpolation — unlike
/// [`fail_region_not_found`], which the name leg's `Scene.cs` 5414 does.
pub const LANDMARK_NO_REGION: &str = "Landmark region not found";

/// `HandleTeleportLandmarkRequest`'s missing-asset refusal (Q916):
/// `c.SendTeleportFailed("Could not find the landmark asset data")`
/// (`LLClientView.cs` 10730 at Pin10 `7dbaf74dd6`), sent when the grid's asset
/// service and the viewer's own asset server both answer null for the
/// `LandmarkID`. The sentence is the pin's own and carries no interpolation —
/// the log line beside it (10729) names the identifier and the packet does not.
pub const LANDMARK_NO_ASSET: &str = "Could not find the landmark asset data";

/// `HandleTeleportLandmarkRequest`'s unreadable-asset refusal (Q916):
/// `c.SendTeleportFailed("Could not read the landmark asset data")`
/// (`LLClientView.cs` 10743 at Pin10 `7dbaf74dd6`), sent from the `catch`
/// around `new AssetLandmark(lma)` (10739-10745). The pin's comment on that
/// catch names the three bodies it covers — "empty, cut short or of another
/// format" — and Ferroan's decode covers the same three: an empty body has no
/// `region_id`, a cut-short body has no `local_pos`, and another format's text
/// fails both legs. The identifier is logged and not sent, as at 10742.
pub const LANDMARK_UNREADABLE: &str = "Could not read the landmark asset data";

/// `Scene.RequestTeleportLocation`'s unresolvable-name refusal (Q511):
/// `$"The region '{regionName}' could not be found."` (`Scene.cs` 5414 at
/// Pin10 `7dbaf74dd6`), sent when the handle the name resolved to is zero —
/// the grid answered no region, or the name is this region's own and the
/// caller's own case-insensitive test already sent it here. The sentence is
/// the pin's interpolation and nothing else; the name inside it is the
/// script's own text, bounded by `script.chunk-bytes` before it reached the
/// frame (docs/LIMITS.md), and the pin caps no name either.
pub fn fail_region_not_found(name: &str) -> String {
    format!("The region '{name}' could not be found.")
}

/// Region rectangle and the avatar facts `TeleportAgentWithinRegion` reads.
pub struct TeleportRegion {
    pub world_x: u32,
    pub world_y: u32,
    pub size_x: f32,
    pub size_y: f32,
    /// `RegionInfo.DefaultLandingPoint`. The field initializer is `(128, 128, 30)`.
    pub default_landing: [f32; 3],
    /// `Appearance.AvatarHeight / 2`. Login stores an appearance, so this is
    /// not the 0.8 m null-appearance fallback.
    pub half_height: f32,
    pub allow_movement: bool,
    pub godlike: bool,
    /// Login position, then the landed position. The region reads it at logout.
    pub position: Arc<Mutex<[f32; 3]>>,
}

impl Clone for TeleportRegion {
    fn clone(&self) -> Self {
        Self {
            world_x: self.world_x,
            world_y: self.world_y,
            size_x: self.size_x,
            size_y: self.size_y,
            default_landing: self.default_landing,
            half_height: self.half_height,
            allow_movement: self.allow_movement,
            godlike: self.godlike,
            position: Arc::clone(&self.position),
        }
    }
}

impl std::fmt::Debug for TeleportRegion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TeleportRegion")
            .field("world_x", &self.world_x)
            .field("world_y", &self.world_y)
            .field("size_x", &self.size_x)
            .field("size_y", &self.size_y)
            .field("default_landing", &self.default_landing)
            .field("half_height", &self.half_height)
            .field("allow_movement", &self.allow_movement)
            .field("godlike", &self.godlike)
            .finish_non_exhaustive()
    }
}

impl TeleportRegion {
    /// A 256 m region whose handle is zero.
    #[cfg(test)]
    pub(crate) fn flat(position: [f32; 3]) -> Self {
        Self {
            world_x: 0,
            world_y: 0,
            size_x: 256.0,
            size_y: 256.0,
            default_landing: DEFAULT_LANDING,
            half_height: 1.9 / 2.0,
            allow_movement: true,
            godlike: false,
            position: Arc::new(Mutex::new(position)),
        }
    }
}

/// `Util.CompareRegionHandles`'s seven-argument overload (`Util.cs` 484-496 at
/// Pin10 `7dbaf74dd6`): the position inside the region at world origin
/// `(region_x, region_y)` and size `(size_x, size_y)` that `handle`'s own world
/// location names, or `None` when the position falls outside that rectangle.
/// The landmark leg is this overload's caller — `EntityTransferModule.
/// RequestTeleportLandmark` 1660 passes `GridRegion`'s `RegionLocX`,
/// `RegionLocY`, `RegionSizeX` and `RegionSizeY`, and the circuit holds a
/// `TeleportRegion` only for the region it serves and not for the destination
/// row the grid answers, which is why the rectangle arrives as arguments.
///
/// The subtraction is the pin's signed one, and it is signed for a reason the
/// other overload does not share. 484-496 computes `uhX - regionX` with `uhX`
/// a `uint` (428) and `regionX` an `int` (`IGridService.cs` 229, 236-237), and
/// C# promotes a `uint` and an `int` to `long`, so the difference goes negative
/// and a position in a region **west** of the handle's own still reduces:
/// handle 0 at offset 1000 against a region at 1000 answers `0`, not "outside".
/// `fixtures/landmark/round.json`'s `compareRegionHandles.cases` holds the
/// pin's own rows for that, and a `u32` subtraction answers `None` where the pin
/// answers `true` — which on this leg is not a harmless miss, because
/// `circuit.rs` then falls back to the landmark's own world position under the
/// destination row's handle (`EntityTransferModule.cs` 1665-1667) and the
/// avatar lands outside the region it was told it entered. Both inputs come
/// from outside — the handle out of the landmark asset's bytes, the rectangle
/// out of the grid's reply — and neither is range-checked on the way in.
///
/// `region_offset` is the pin's *other* overload and keeps a `u32` subtraction,
/// because 455-467 subtracts `RegionInfo.WorldLocX`, a `uint` (`RegionInfo.cs`
/// 67-68), from `uhX`, also a `uint`, and so wraps. The two must not be merged
/// back into one helper.
///
/// `region_x`/`region_y` stay `u32` rather than widening to the pin's `int`:
/// every value that can arrive is `0..=int32::MAX`, the grid reader parsing a
/// cell as an `i32` and keeping the non-negative ones. A negative `locX` is
/// therefore never one of them, though the pin keeps its sign and wraps it in
/// `RegionHandle` and teleports to the row — that divergence is recorded in
/// `crates/ferroan-region/entries/landmark-region-source-q482e.md`. Above
/// `int32::MAX` the two agree by refusing: the pin's `Convert.ToInt32`
/// (`IGridService.cs` 332-335) throws on such a cell and the connector answers
/// null (`GridServicesConnector.cs` 229-248), the module reading the null as
/// its miss sentence (`EntityTransferModule.cs` 1653-1656), while this reader
/// refuses the same cell, its `i32` parse failing — the leg answers the miss
/// and the circuit sends the pin's own packet. The bounds are inclusive at
/// zero and exclusive at the size, as the pin's are.
pub fn compare_region_handles(
    handle: u64,
    position: [f32; 3],
    region_x: u32,
    region_y: u32,
    size_x: f32,
    size_y: f32,
) -> Option<[f32; 3]> {
    let hx = (handle >> 32) as u32;
    let hy = handle as u32;
    // The pin's uint-minus-int promotes to long, so its difference is signed,
    // and its sum is a double and never a float: 487-488 add
    // `(double)handleOffset.X`. Widening each operand to `f64` first is the same
    // arithmetic: both are below 2^32, the difference is an exact integer, and
    // `f64: From<i64>` does not exist to write the pin's order directly. One
    // fixture row holds the cast: a sum of `256 - 2^-24` reads inside a 256 m
    // region, where the same sum rounded to a float before the bound is 256 and
    // refuses.
    let px = f64::from(hx) - f64::from(region_x) + f64::from(position[0]);
    let py = f64::from(hy) - f64::from(region_y) + f64::from(position[1]);
    if px >= 0.0 && px < f64::from(size_x) && py >= 0.0 && py < f64::from(size_y) {
        Some([px as f32, py as f32, position[2]])
    } else {
        None
    }
}

/// `Util.CompareRegionHandles`'s four-argument `RegionInfo` overload
/// (`Util.cs` 455-467 at Pin10 `7dbaf74dd6`), over this region's world origin
/// and size: `EntityTransferModule.Teleport` 654 reaches that overload with
/// `m_sceneRegionInfo`, and every request that stays on this region — the
/// viewer's own, the home leg's and the source hop's — comes here through
/// `teleport_to` in `circuit.rs`.
///
/// It subtracts in `u32` and **not** the signed difference
/// [`compare_region_handles`] computes, because the pin's operands are both
/// `uint` on this overload — `uhX` (`Util.cs` 428) and
/// `RegionInfo.WorldLocX`/`WorldLocY` (`RegionInfo.cs` 67-68) — so C# wraps the
/// difference instead of promoting the pair to `long`. A position west of this
/// region therefore wraps to a difference near `u32::MAX` that the size bound
/// refuses, rather than going negative where the position's own offset can lift
/// it back inside. The four duplicated lines are the point: the two overloads
/// do not share arithmetic, and one helper hiding the difference is what merged
/// them in the first place. The bounds are inclusive at zero and exclusive at
/// the size, as the pin's are.
pub(crate) fn region_offset(
    handle: u64,
    position: [f32; 3],
    region: &TeleportRegion,
) -> Option<[f32; 3]> {
    let hx = (handle >> 32) as u32;
    let hy = handle as u32;
    // uint minus uint, then the sum is widened to double (`Util.cs` 458-459):
    // the difference wraps and stays positive.
    let px = f64::from(hx.wrapping_sub(region.world_x)) + f64::from(position[0]);
    let py = f64::from(hy.wrapping_sub(region.world_y)) + f64::from(position[1]);
    if px >= 0.0 && px < f64::from(region.size_x) && py >= 0.0 && py < f64::from(region.size_y) {
        Some([px as f32, py as f32, position[2]])
    } else {
        None
    }
}

pub(crate) fn start_packet(flags: u32) -> TeleportStart {
    let mut message = TeleportStart::default();
    message.info.teleport_flags = flags;
    message
}

pub(crate) fn local_packet(
    agent: Uuid,
    position: [f32; 3],
    look_at: [f32; 3],
    flags: u32,
) -> TeleportLocal {
    TeleportLocal {
        info: teleport_local::Info {
            agent_id: agent,
            location_id: LOCATION_ID,
            position: Vec3::from_array(position),
            look_at: Vec3::from_array(look_at),
            teleport_flags: flags,
        },
    }
}

pub(crate) fn failed_packet(agent: Uuid, reason: &str) -> TeleportFailed {
    let mut message = TeleportFailed::default();
    message.info.agent_id = agent;
    message.info.reason = str_field(reason);
    message
}

/// `LLClientView.SendRegionHandle` (3828-3834 at Pin10
/// `7dbaf74dd6`), the reply to a `RegionHandleRequest` (Q916): the two fields
/// the packet carries and nothing else. The identifier is the one the *request*
/// named, passed straight through from `ServiceThrottleModule.OnRegionHandleRequest`
/// (132) rather than read back off the grid row, because the row may answer null
/// and the pin still echoes what was asked. There is no agent field: the packet
/// carries one block, and the reply goes on the circuit that asked.
pub(crate) fn region_handle_reply(region_id: Uuid, region_handle: u64) -> RegionIDAndHandleReply {
    RegionIDAndHandleReply {
        reply_block: region_id_and_handle_reply::ReplyBlock {
            region_id,
            region_handle,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_handle_keeps_a_position_inside_a_moved_region() {
        let mut region = TeleportRegion::flat([128.0, 128.0, 25.0]);
        region.world_x = 256_000;
        region.world_y = 256_000;
        let handle = (256_000u64 << 32) | 256_000;
        let Some(offset) = region_offset(handle, [40.0, 200.0, 30.0], &region) else {
            panic!("the home handle is this region");
        };
        assert_eq!(offset, [40.0, 200.0, 30.0]);
        assert!(region_offset(0, [10.0, 10.0, 30.0], &region).is_none());
        assert!(region_offset(handle, [256.0, 10.0, 30.0], &region).is_none());
    }

    /// `CompareRegionHandles`'s seven-argument overload on its own (Q482e): the
    /// landmark leg reduces the landmark's position against the *destination*
    /// row's rectangle, which `region_offset` cannot carry because the circuit
    /// holds only the region it serves. The cases are the pin's own rows from
    /// `fixtures/landmark/round.json`'s `compareRegionHandles.cases` — the
    /// identity, the two axes' outside, one below each edge — plus the three
    /// signed-difference rows this port's `u32` signature can carry faithfully,
    /// and the `u32::MAX` handle word against `int32::MAX`.
    #[test]
    fn compare_region_handles_reduces_a_position_inside_the_named_rectangle() {
        // The identity: a handle whose world location *is* the rectangle's
        // origin keeps the position, and the third axis rides through.
        assert_eq!(
            compare_region_handles(0, [40.0, 200.0, 30.0], 0, 0, 256.0, 256.0),
            Some([40.0, 200.0, 30.0])
        );
        // Outside, on each axis in turn.
        assert!(
            compare_region_handles(0, [256.0, 10.0, 30.0], 0, 0, 256.0, 256.0).is_none(),
            "the x size is the exclusive upper edge"
        );
        assert!(
            compare_region_handles(0, [10.0, 256.0, 30.0], 0, 0, 256.0, 256.0).is_none(),
            "the y size is the exclusive upper edge"
        );
        // One below each edge is in, so the test above is the edge and not a
        // wider refusal.
        assert_eq!(
            compare_region_handles(0, [255.5, 10.0, 30.0], 0, 0, 256.0, 256.0),
            Some([255.5, 10.0, 30.0])
        );
        // The signed difference, which is the whole reason this overload is not
        // `region_offset`'s. The handle's own word is a thousand metres *west*
        // of the destination's, so the raw difference is -1000 and the pin
        // promotes the pair to `long` and keeps it negative
        // (`Util.cs` 486-487 over `IGridService.cs` 229); the position's own
        // offset then lifts it back to zero and the pin answers true. A `u32`
        // subtraction wraps to 2^32 - 1000, widens past the size and answers
        // false — which on this leg lands the avatar at the landmark's own
        // world position under the destination row's handle.
        assert_eq!(
            compare_region_handles(0, [1000.0, 0.0, 0.0], 1000, 0, 256.0, 256.0),
            Some([0.0, 0.0, 0.0]),
            "fixture row negative-difference-corrected-by-the-offset"
        );
        // One metre short of the same lift, and the pin refuses: the bound is
        // the size and not the difference's sign.
        assert!(
            compare_region_handles(0, [999.0, 0.0, 0.0], 1000, 0, 256.0, 256.0).is_none(),
            "fixture row negative-difference-that-falls-short"
        );
        // The same lift on the other axis, one grid slot north: the handle's y
        // word is 256 below the destination's y and the offset is 300, so the
        // signed difference is 44 and the pin answers true at `0,44,5`.
        assert_eq!(
            compare_region_handles(
                (256_000u64 << 32) | 256_000,
                [0.0, 300.0, 5.0],
                256_000,
                256_256,
                256.0,
                256.0
            ),
            Some([0.0, 44.0, 5.0]),
            "fixture row one-grid-slot-north-negative-raw-difference"
        );
        // The `u32::MAX` handle word against `int32::MAX`: the signed
        // difference is 2^31 and the pin refuses. Its fixture companion pairs
        // the same handle with `regionX = -1`, which this signature cannot
        // carry and the grid reader refuses upstream, so the pin's `false`
        // there is not reproduced here.
        assert!(
            compare_region_handles(
                (u32::MAX as u64) << 32,
                [0.0, 0.0, 0.0],
                i32::MAX as u32,
                0,
                256.0,
                256.0
            )
            .is_none(),
            "fixture row uint-max-x-against-int-max"
        );
    }

    /// Every `compareRegionHandles.cases` row this port's signature can carry,
    /// replayed against the pin's own recorded `returned` and
    /// `regionOffsetBits` instead of hand-transcribed literals (Q482e). The
    /// replay is exact because the pin's arithmetic is: `uhX - regionX`
    /// promotes the `uint` and the `int` to `long` and the sum is a `double`
    /// (`Util.cs` 484-496 at Pin10 `7dbaf74dd6`), a difference below 2^32 is
    /// exact in f64, and the pin's `(float)px` cast is the port's `px as f32`.
    /// That the sum is a `double` and not a `float` is a claim one recorded row
    /// can falsify, and `double-sum-inside-where-a-float-sum-would-refuse` is
    /// the row that holds it: its exact sum `256 - 2^-24` reads inside a 256 m
    /// region, where the same sum rounded to a float before the bound is 256 and
    /// refuses. A double sum and a float sum answer every other carryable row
    /// alike, so without this one the recording would not tell the two apart.
    /// The rows with a negative `regionX`/`regionY` are the ones the `u32`
    /// signature cannot carry — the grid reader refuses a negative `locX`
    /// upstream — and the partition asserts that rule per row instead of
    /// feeding the wrap: the `uint-max` handle word against `regionX = -1`
    /// computes a difference of 0 through the wrap and reads true, where the
    /// pin computes 4294967296 and refuses.
    #[test]
    fn compare_region_handles_replays_every_carryable_fixture_row() {
        let document: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/landmark/round.json"))
                .expect("the landmark fixture is JSON");
        let pin = document["pin"]
            .as_str()
            .expect("the fixture carries its pin");
        assert_eq!(pin.len(), 40, "the pin is a full revision");
        assert!(
            pin.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "the pin is a revision"
        );
        let section = &document["compareRegionHandles"];
        // The three overload signatures, read back from the recording. The
        // landmark leg calls the seven-argument one (`Util.cs` 484-496) that
        // the cases drive and `compare_region_handles` mirrors; the RegionInfo
        // overload is `region_offset`'s; the regionhandle overload has no
        // caller in this tree and is asserted only so all three stay
        // accounted for.
        let leg = section["overloadTheLandmarkLegCalls"]
            .as_str()
            .expect("the fixture records the overload the landmark leg calls");
        assert!(
            leg.contains("seven-argument"),
            "the landmark leg's overload is the seven-argument one"
        );
        let overloads = section["overloads"].as_array().expect("the overloads");
        assert_eq!(overloads.len(), 3, "Util.cs carries three overloads");
        assert!(
            overloads[2]["signature"]
                .as_str()
                .is_some_and(|signature| signature.starts_with(
                    "Boolean CompareRegionHandles(System.UInt64 handle, OpenMetaverse.Vector3 handleOffset, System.Int32 regionX, System.Int32 regionY, System.Int32 regionSizeX, System.Int32 regionSizeY, out"
                )),
            "the recorded seven-argument signature is the case shape"
        );
        assert!(
            overloads[0]["signature"].as_str().is_some_and(|signature| {
                signature.contains("OpenSim.Framework.RegionInfo region")
            }),
            "the recorded RegionInfo overload is region_offset's"
        );
        assert!(
            overloads[1]["signature"]
                .as_str()
                .is_some_and(|signature| signature.contains("System.UInt64 regionhandle")),
            "the regionhandle overload is recorded as Util.cs carries it"
        );
        let cases = section["cases"].as_array().expect("the cases");
        // The floor the teleport-flags binding test carries, so an emptied or
        // truncated array cannot read as green over no rows.
        assert!(cases.len() >= 20, "only {} cases recorded", cases.len());
        let mut driven = 0;
        for case in cases {
            let name = case["name"]
                .as_str()
                .unwrap_or_else(|| panic!("a case carries no name"));
            let region_x = case["regionX"]
                .as_i64()
                .unwrap_or_else(|| panic!("{name} carries no regionX"));
            let region_y = case["regionY"]
                .as_i64()
                .unwrap_or_else(|| panic!("{name} carries no regionY"));
            if region_x < 0 || region_y < 0 {
                // The rule the `u32` signature rests on: the grid reader
                // refuses a negative cell upstream, so this row is not driven
                // and must not be fed the wrap.
                continue;
            }
            driven += 1;
            let handle: u64 = case["handle"]
                .as_str()
                .unwrap_or_else(|| panic!("{name} carries no handle"))
                .parse()
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let offset_words = case["handleOffsetBits"]
                .as_array()
                .unwrap_or_else(|| panic!("{name} carries no handleOffsetBits"));
            assert_eq!(offset_words.len(), 3, "{name} carries three offset words");
            let word = |value: &serde_json::Value| -> u32 {
                u32::from_str_radix(
                    value
                        .as_str()
                        .unwrap_or_else(|| panic!("{name} carries no offset word")),
                    16,
                )
                .unwrap_or_else(|error| panic!("{name}: {error}"))
            };
            let position = [
                word(&offset_words[0]),
                word(&offset_words[1]),
                word(&offset_words[2]),
            ]
            .map(f32::from_bits);
            let returned = case["returned"]
                .as_bool()
                .unwrap_or_else(|| panic!("{name} records no verdict"));
            let got = compare_region_handles(
                handle,
                position,
                u32::try_from(region_x).unwrap_or_else(|error| panic!("{name}: {error}")),
                u32::try_from(region_y).unwrap_or_else(|error| panic!("{name}: {error}")),
                case["regionSizeX"]
                    .as_f64()
                    .unwrap_or_else(|| panic!("{name} carries no regionSizeX"))
                    as f32,
                case["regionSizeY"]
                    .as_f64()
                    .unwrap_or_else(|| panic!("{name} carries no regionSizeY"))
                    as f32,
            );
            if returned {
                let expected = case["regionOffsetBits"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{name} records no regionOffsetBits"));
                assert_eq!(expected.len(), 3, "{name} records three offset words");
                let [ox, oy, oz] = got.unwrap_or_else(|| panic!("{name} the pin answers true"));
                assert_eq!(
                    ox.to_bits(),
                    word(&expected[0]),
                    "{name} the x offset is the pin's"
                );
                assert_eq!(
                    oy.to_bits(),
                    word(&expected[1]),
                    "{name} the y offset is the pin's"
                );
                assert_eq!(
                    oz.to_bits(),
                    word(&expected[2]),
                    "{name} the z offset is the pin's"
                );
            } else {
                assert!(got.is_none(), "{name} the pin refuses and the port must");
            }
        }
        // The vacuity floor: the replay drove at least the rows the fixture
        // carried for this signature when the test was written.
        assert!(
            driven >= 17,
            "only {driven} rows are carryable by the signature"
        );
    }

    /// The two legs no longer share arithmetic (Q482e), so they no longer agree
    /// everywhere. `region_offset` keeps the four-argument `RegionInfo`
    /// overload's unsigned difference (`Util.cs` 455-467 over `RegionInfo.cs`
    /// 67-68) and `compare_region_handles` the seven-argument overload's signed
    /// one; they part exactly where the handle's word lies west of the
    /// rectangle by less than the position's offset. The reverse parting needs
    /// a region word within 255 of `u32::MAX`, which the pin's own
    /// `Convert.ToInt32` (`IGridService.cs` 332-335) throws on, so on every
    /// rectangle a grid row can deliver the signed shape is the superset.
    ///
    /// The sweep carries one handle west in x and on the origin in y beside one
    /// west in both axes, because a mutation of the x difference alone leaves
    /// the y difference wrapping and the row refusing whatever the x line then
    /// answers; only the split-axis row makes the x line observable. The pair of
    /// assertions before the sweep does the same for the y difference, which the
    /// sweep's west branch — keyed on x alone — cannot see.
    #[test]
    fn region_offset_and_compare_region_handles_part_west_of_the_origin() {
        let mut region = TeleportRegion::flat([128.0, 128.0, 25.0]);
        region.world_x = 256_000;
        region.world_y = 256_000;
        // West in y only, with x on the rectangle's own word.
        let west_in_y = (256_000u64 << 32) | 255_900;
        assert_eq!(
            compare_region_handles(
                west_in_y,
                [0.0, 100.0, 30.0],
                region.world_x,
                region.world_y,
                region.size_x,
                region.size_y
            ),
            Some([0.0, 0.0, 30.0]),
            "the signed y difference lifts back inside"
        );
        assert!(
            region_offset(west_in_y, [0.0, 100.0, 30.0], &region).is_none(),
            "the wrapped y difference is past the size"
        );
        let handles = [
            0u64,
            (255_900u64 << 32) | 255_900,
            (255_900u64 << 32) | 256_000,
            (256_000u64 << 32) | 256_000,
            ((u32::MAX as u64) << 32) | 7,
        ];
        let positions = [
            [40.0, 200.0, 30.0],
            [100.0, 100.0, 30.0],
            [256.0, 10.0, 30.0],
            [-1.0, 10.0, 30.0],
        ];
        let mut seen_some = false;
        let mut seen_none = false;
        let mut seen_parting = false;
        for handle in handles {
            let hx = (handle >> 32) as u32;
            for position in positions {
                let signed = compare_region_handles(
                    handle,
                    position,
                    region.world_x,
                    region.world_y,
                    region.size_x,
                    region.size_y,
                );
                let unsigned = region_offset(handle, position, &region);
                seen_some |= signed.is_some() || unsigned.is_some();
                seen_none |= signed.is_none() && unsigned.is_none();
                if hx >= region.world_x {
                    assert_eq!(
                        unsigned, signed,
                        "not west of the origin the two shapes are the same difference"
                    );
                } else {
                    // West: the wrapped difference is already past the size and
                    // the position's offset cannot bring it back, so this leg
                    // answers false wherever the other may answer true.
                    assert!(
                        unsigned.is_none(),
                        "the wrapped difference is past the size"
                    );
                    seen_parting |= signed.is_some();
                }
            }
        }
        assert!(seen_some && seen_none, "the sweep reached both outcomes");
        assert!(
            seen_parting,
            "the sweep reached a cell the two overloads part on"
        );
    }

    /// The flag pair the landmark leg sends, measured out of the pin's own
    /// compiled enum rather than read off a comment (Q482e). The circuit's
    /// landmark cases take their expected `TeleportFlags` from these two
    /// constants, so nothing else in the tree compares their value with the
    /// pin and a drifted bit would leave every one of them green. Unlike the
    /// estate handler's `ViaLocation`, whose call site carries the bare
    /// literal 16, the pin's `RequestTeleportLandmark` passes enum members and
    /// no number, so the reflection recording is the only witness of the pair's
    /// value; it covers the whole enum, of which these are two members.
    #[test]
    fn the_landmark_flag_constants_are_the_pins_measured_members() {
        let document: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/estate-handler/teleport-flags.json"
        ))
        .expect("the teleport flags fixture is JSON");
        assert!(
            document["revision"]
                .as_str()
                .is_some_and(|revision| revision.len() == 40),
            "the fixture carries the pin it was measured at"
        );
        // `Type.FullName` keeps the nesting separator .NET uses for a nested
        // type, so the member is `Constants+TeleportFlags` inside
        // `OpenSim.Framework`.
        assert_eq!(
            document["enum"].as_str(),
            Some("OpenSim.Framework.Constants+TeleportFlags"),
            "the fixture measures the enum the teleport flags come from"
        );
        assert_eq!(
            document["underlying_type"].as_str(),
            Some("System.UInt32"),
            "the pin's enum is unsigned, as the packet field it feeds is"
        );
        let members = document["members"].as_array().expect("the members array");
        // The count guard the estate handler's own binding test carries, so an
        // emptied or truncated array cannot read as green over no rows: the
        // pin's enum holds twenty-two members at this revision.
        assert!(
            members.len() >= 22,
            "only {} members recorded",
            members.len()
        );
        let measured = |name: &str| -> u64 {
            let member = members
                .iter()
                .find(|recorded| recorded["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the pin's enum has no {name}"));
            member["value"]
                .as_u64()
                .unwrap_or_else(|| panic!("{name} records no number"))
        };
        assert_eq!(
            u64::from(VIA_LANDMARK),
            measured("ViaLandmark"),
            "the landmark leg's ViaLandmark is not the pin's measured member"
        );
        assert_eq!(
            u64::from(SET_LAST_TO_TARGET),
            measured("SetLastToTarget"),
            "the landmark leg's SetLastToTarget is not the pin's measured member"
        );
        // Q916's home leg ORs this one with `SetLastToTarget` at
        // `EntityTransferModule.cs` 1753-1754, and `circuit_tests.rs`'s two
        // same-grid hop tests read it back out of the same recording through
        // `scene_call.rs`'s `pin_flag`. It joins the two above because the home
        // door now sends it and nothing else in the tree compared its value.
        assert_eq!(
            u64::from(VIA_HOME),
            measured("ViaHome"),
            "the home leg's ViaHome is not the pin's measured member"
        );
        // The two members are distinct bits, so the pair the leg ORs is neither
        // one alone and a constant that shadowed the other's bit fails above.
        assert_ne!(
            measured("ViaLandmark"),
            measured("SetLastToTarget"),
            "the pin's two members are no longer distinct bits"
        );
        assert_ne!(
            measured("ViaHome"),
            measured("SetLastToTarget"),
            "the pin's home bit is no longer distinct from the pair's other half"
        );
        assert_ne!(
            measured("ViaHome"),
            measured("ViaLandmark"),
            "the two legs' Via bits are no longer distinct, so one leg's flag \
             word could pass for the other's"
        );
    }
}
