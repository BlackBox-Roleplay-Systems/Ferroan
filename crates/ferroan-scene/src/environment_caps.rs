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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (DeleteExtEnvironmentSettings 412-447: the query read 414-422, the
//       region arm 424-428, the parcel arm 429-437 and the success body
//       439-446; GetExtEnvironmentSettings 449-506: the query read 451-458,
//       the presence test 460-466, the estate gate and the parcel lookup
//       475-480, the default reply 481-487, `ToCapBytes` 490 and the null
//       body 493-500; GetEnvironmentSettings 676-719: the presence test
//       682-688, the estate gate and the positional lookup 694-700, the
//       `GetRegionEnvironment` fallback 701 and `ToCapWLBytes` 703)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (StoreEnvironment 2152-2168: the last-version read 2154, the null
//       assignment 2155 and the `-1` 2156-2157, and the two calls
//       2165-2166)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The scene half of the two environment capabilities: what their two get
//! handlers read, and the parcel half of their delete.
//!
//! The handlers themselves live in `ferroan-region`'s `environment_caps`,
//! beside the cap dispatch the pin's `processEnv` (372-388) and
//! `processExtEnv` (390-410) carry. What comes here is the part of each body
//! that reads state the region's cap layer cannot reach on its own thread:
//! the presence the pin's `GetScenePresence` answers (460, 682), the parcel
//! the land channel's `GetLandObject` answers (431, 477, 696) with its stored
//! environment cell, and the clear `LandObject.StoreEnvironment(null)` (2152-
//! 2168) performs on that one parcel — the cell, the version, the persist and
//! the walk over the viewers standing on it.
//!
//! The region environment is **not** here. `GetRegionEnvironment()` (1007-1010)
//! reads two slots of [`EnvironmentModule`](crate::EnvironmentModule), and the
//! region's cap layer holds that module's handle already — the light-share push
//! reads it the same way — so the get's fallback and every reply's `regionID`
//! are read there and not through a second frame round trip.

use crate::viewer_environment::ViewerEnvironment;

/// Which parcel the pin looks up before answering a get, and the key it looks
/// it up by.
///
/// The three arms are the three shapes the two handlers take, and the choice
/// is the handler's: `GetExtEnvironmentSettings` names the parcel the query's
/// `parcelid` gave it (451-458, 477) or names none (471), while
/// `GetEnvironmentSettings` takes no query at all and looks up the parcel the
/// asking viewer stands on (696-697).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentCapsParcel {
    /// `GetLandObject(parcelid)` (477): the parcel the query's local id names.
    /// The pin's `-1` — what an absent, empty or unparseable `parcelid` leaves
    /// (451, 456, and `Int32.TryParse`'s `out` on failure) — is
    /// [`Self::Region`], which reaches no land object at all.
    Id(i32),
    /// `GetLandObject(sp.AbsolutePosition.X, sp.AbsolutePosition.Y)` (696):
    /// the parcel under the asking viewer, which the frame reads off the
    /// presence it just resolved (682).
    AtPosition,
    /// `parcelid == -1` at 471: the pin takes `GetRegionEnvironment()` and
    /// never reaches a land object, so no lookup runs and the estate flag at
    /// 475 is never read.
    Region,
}

/// What the two get handlers read off the scene, in the pin's order.
#[derive(Clone, Debug)]
pub struct EnvironmentCapsRead {
    /// `m_scene.GetScenePresence(agentID)` answered null (460, 682): the
    /// handler answers 503 with a `Retry-After` of 5 and no body, and reads
    /// nothing else.
    pub absent: bool,
    /// `land.LandData.Environment` (479, 698) for the parcel
    /// [`EnvironmentCapsParcel`] named, or `None` for the three answers that
    /// are not a cell: the parcel the map does not hold, the parcel whose cell
    /// is empty, a cell that will not parse, and — because 475 and 694 gate
    /// both lookups on it — a region whose estate does not allow the
    /// override, where the pin never reaches the land object.
    ///
    /// A cell is answered as a fresh [`ViewerEnvironment`] and not as a
    /// reference: the parcel map is the frame's, it is replaced wholesale by
    /// every edit, and the answer crosses the frame's reply channel.
    pub parcel_environment: Option<ViewerEnvironment>,
}

/// What one parcel's delete ran, for the handler's refresh (435) and its
/// success body (439-446).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentCapsDeleteOutcome {
    /// `GetLandObject(parcel)` answered null, or answered a land object whose
    /// `LandData` is null (431-432). The pin stores nothing and runs nothing
    /// inside that `if`, and still answers its success body — the reply at
    /// 439-446 is outside the `if (parcel == -1)` and reports `success` true
    /// on every path this handler has.
    pub found: bool,
    /// The parcel's environment version moved (2163), so `UpdateLandObject`
    /// (2165) and `SendLandUpdateToAvatarsOverMe` (2166) ran. A parcel that
    /// already carried [`NO_ENVIRONMENT_VERSION`](crate::parcels::NO_ENVIRONMENT_VERSION)
    /// with a null cell moves nothing and walks no viewer, which is why
    /// deleting a parcel with no environment is silent to everyone standing
    /// on it.
    pub moved: bool,
}
