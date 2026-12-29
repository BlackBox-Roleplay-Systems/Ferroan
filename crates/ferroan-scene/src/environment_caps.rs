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
//       `GetRegionEnvironment` fallback 701 and `ToCapWLBytes` 703;
//       SetExtEnvironmentSettings 508-674: the presence test 517-522, the
//       query block 524-547, the parcel test and the two arms 552-577, the
//       `try` at 579, the cell the parcel arm seeds at 576 and 587 and the
//       two stores 617-628; SetEnvironmentSettings 721-807: the estate gate
//       729-733, the presence test 735-740, the forced-environment test
//       742-746 and the positional cell test 748-753)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (StoreEnvironment 2152-2168: the last-version read 2154, the null
//       assignment 2155 and the `-1` 2156-2157, the `++` 2160 and the
//       write-back into the environment's own `version` 2161, the comparison
//       2163 and the two calls 2165-2166)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The scene half of the two environment capabilities: what their two get
//! handlers read, what their two setters' gates answer, and the parcel half of
//! their delete and of their store.
//!
//! The handlers themselves live in `ferroan-region`'s `environment_caps`,
//! beside the cap dispatch the pin's `processEnv` (372-388) and
//! `processExtEnv` (390-410) carry. What comes here is the part of each body
//! that reads state the region's cap layer cannot reach on its own thread:
//! the presence the pin's `GetScenePresence` answers (460, 517, 682, 735), the
//! parcel the land channel's `GetLandObject` answers (431, 477, 564, 696, 748)
//! with its stored environment cell, the clear
//! `LandObject.StoreEnvironment(null)` (2152-2168) the delete performs on that
//! one parcel, and the value-carrying store the same method performs on it for
//! the setter — the cell, the version, the persist and the walk over the
//! viewers standing on it.
//!
//! The two setters arrive here as **gates and not as bodies**. `SetExtEnvironmentSettings`
//! reads its query at 524-547 and its body at 579-674, and `SetEnvironmentSettings`
//! reads its gates at 729-753 and its body at 754-786; neither body is reachable
//! from the frame, because both parse a request stream the cap layer holds and
//! the frame does not read. What the frame answers is therefore whether the body
//! runs at all, and what it would have been seeded from: [`EnvironmentCapsWrite`]
//! and [`EnvironmentCapsRegionWrite`] are the two gates, and the region's cap
//! layer builds the [`ViewerEnvironment`] and hands it to
//! [`EnvironmentCapsParcelStore`] on the parcel arm or to
//! [`EnvironmentModule::store_on_region`](crate::EnvironmentModule) on the
//! region's, once they say `Open`. The pin's own order is why: every refusal in both handlers
//! is a `goto Error` before 579 and 754, so nothing is stored on any of them and
//! the body's deserialisation at 581 and 756 is never reached. (`SetEnvironmentSettings`
//! also carries 767-774's body-shape refusal, which is a property of the stream
//! and not of any state here.)
//!
//! The region environment is **not** here. `GetRegionEnvironment()` (1007-1010)
//! reads two slots of [`EnvironmentModule`](crate::EnvironmentModule), and the
//! region's cap layer holds that module's handle already — the light-share push
//! reads it the same way — so the get's fallback and every reply's `regionID`
//! are read there and not through a second frame round trip. 559's
//! `m_scene.RegionEnvironment` is the same slot, and 576's
//! `lchannel.LandData.Environment` is a parcel cell the frame does hold, which
//! is the one half of the seed [`EnvironmentCapsWrite::Open`] carries back.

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
    /// The pin's `-1` — what a query that does not hold `parcelid` leaves, 451's
    /// initialiser surviving because 454's `ContainsKey` is false — is
    /// [`Self::Region`], which reaches no land object at all. A key the query
    /// does hold is 456's `TryParse`, whose `out` is written `0` on failure, so
    /// an empty, whitespace, overflowing or unparseable value names local parcel
    /// 0 and takes [`Self::Id`] instead.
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

/// `SetExtEnvironmentSettings` 524-547's two query values, parsed on the
/// region side because the cap layer owns the HTTP request and the frame does
/// not read one.
///
/// The three arms are the block's three answers, and the frame does not re-run
/// the parse: [`Self::Parsed`] is the state 547 leaves, in which 528's and 536's
/// `Int32.TryParse` both succeeded and 542's `track != -1` was false. A
/// [`Self::Parsed`] therefore always carries `track: -1`, and the field is kept
/// because 512-513 initialise the pair and 544's refusal names the second of
/// them — the region's query test reads the two together and not one half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentCapsQuery {
    /// 524-546 ran clean. `parcel` is the `parcelid` and its `-1` initialiser
    /// (512) or the value 528 parsed into it; `track` the `trackno` and its `-1`
    /// (513), 542's test having been false.
    Parsed { parcel: i32, track: i32 },
    /// 530 or 538: the `Int32.TryParse` at 528 or 536 refused the value the
    /// query carried, and the handler answers `Failed to decode request`.
    Decode,
    /// 544: `track != -1` (542), and the handler answers `Environment Track not
    /// supported`.
    Track,
}

/// What the gate half of `SetExtEnvironmentSettings` 508-674 answers. The body
/// is not read and nothing is stored until this says [`Self::Open`]: the pin
/// deserialises at 581, inside the `try` that begins at 579 and after every
/// `goto Error`, so each refusal below leaves 550's `VEnv` unseeded and both
/// stores at 619 and 625 unrun.
///
/// [`Clone`] and [`Debug`] and not [`Copy`] or [`PartialEq`], because
/// [`Self::Open`] carries 576's parsed cell and a [`ViewerEnvironment`] is a
/// whole windlight rather than a number.
///
/// That cell is boxed and [`EnvironmentCapsRead`]'s `parcel_environment` is not,
/// and the difference is the six refusals beside it: an unboxed field makes this
/// enum 232 bytes on every path through it, against `None` on six of its seven
/// arms, and `clippy::large_enum_variant` is a default-warn lint the workspace's
/// clippy leg runs under `-D warnings`. The tree's one recorded answer to that
/// lint is `ferroan-scripting`'s `functions/rsa.rs`, which lost an enum to it and
/// whose document says the lint "is right" and that "the fix is not to box a
/// field but to stop carrying both" — and carrying both is not available here.
/// The alternative to boxing is a second frame round trip for the cell, which
/// would run through [`EnvironmentCapsRead`]'s door and so import the
/// `AllowEnvironmentOverride` gate 475 and 694 put on the two gets and that 564's
/// `GetLandObject` does not carry. What boxing costs is one allocation per
/// `SetExtEnvironmentSettings` parcel-arm request, against a body the same
/// handler already deserialises under `region.cap-body-bytes`.
#[derive(Debug, Clone)]
pub enum EnvironmentCapsWrite {
    /// The gates ran and 579's `try` would run. `region` is 552's `parcel == -1`
    /// arm, whose store is 619's `StoreOnRegion(VEnv)`; `local_id` is 564's
    /// `GetLandObject` argument, whose store is 625's `lchannel.StoreEnvironment`.
    ///
    /// `cell` is 576's `lchannel.LandData.Environment` — the seed 587's
    /// `VEnv ??= m_DefaultEnv.Clone()` fills from — parsed off the parcel cell
    /// by the same expression the two gets run, at 287-289 of
    /// `frame/scene_environment_caps.rs`. It is **not** gated on
    /// `AllowEnvironmentOverride`: 475 and 694 put that flag on the two gets
    /// only, whose one guard in that file is 252, and the setter's
    /// `GetLandObject` at 564 carries no gate at all, so a cell is answered here
    /// under an estate whose read 475 would have refused. `None` is a parcel
    /// with no cell of its own, which 587 fills from `m_DefaultEnv`.
    ///
    /// It is `None` on the `region == true` arm too, and not by omission: 559
    /// seeds from `m_scene.RegionEnvironment`, the environment module's raw slot,
    /// which the region's cap layer reads off the handle it already holds and not
    /// through a second frame round trip — the same division the two gets'
    /// `GetRegionEnvironment()` fallback (1007-1010) runs on.
    ///
    /// [`Self::Open`] is a statement about the gates and nothing more. 582's
    /// `req is OSDMap map`, 584's `map.TryGetValue("environment", …)` and 634's
    /// `else if (req is OSDArray)` are the body's own shape tests and run inside
    /// 579's `try`, after this door; a body that fails all three falls through to
    /// 665's `Error:` with `success` still false at 510 and `message` still 511's
    /// `"Could not process request"`, which is this handler's one difference from
    /// [`EnvironmentCapsRegionWrite`], where the pin hardened the same question
    /// into a named refusal at 767-774. Neither shape test is answerable from
    /// frame state, and the bound the deserialisation at 581 owes is the
    /// region's.
    Open {
        region: bool,
        local_id: i32,
        /// Boxed for the size reason the enum's own document gives, and unboxed
        /// at the boundary: the region's cap layer holds no use for the pointer
        /// and takes the value out of it where it matches this arm.
        cell: Option<Box<ViewerEnvironment>>,
    },
    /// 517-522: `GetScenePresence` answered null, or answered a child agent or
    /// an NPC, and the handler answers `Could not locate your avatar`. All three
    /// disjuncts of 518 are answerable and all take this one answer. The two
    /// gets have no such refusal to share — 461 and 683 test the null alone — so
    /// a child agent and an NPC both read as present to a get and are refused by
    /// a setter, which is the pin's own split.
    Absent,
    /// 528 or 536: `Int32.TryParse` refused the `parcelid` or the `trackno`.
    Decode,
    /// 542: `track != -1`.
    Track,
    /// 554-557: `CanIssueEstateCommand(agentID, false)` refused and the query
    /// named no parcel, 552's true arm. The answer is the region's `StaffGate`,
    /// passed in, because the cap layer holds the scene's permissions and the
    /// frame does not.
    ///
    /// It is **not** consulted before [`Self::Absent`], [`Self::Decode`] or
    /// [`Self::Track`]. 517-546 all run ahead of 552 and the pin answers
    /// `Could not locate your avatar` and `Failed to decode request` first, so a
    /// caller that folded its estate answer before asking this question has
    /// folded one the request never reached.
    Estate,
    /// 565-568: `GetLandObject(parcel)` answered null, or answered a land object
    /// whose `LandData` is null, and the handler answers `Could not locate
    /// requested parcel`. There is no cell to carry, because 576 never runs.
    Parcel,
    /// 571-574: `CanEditParcelProperties(agentID, lchannel,
    /// GroupPowers.AllowEnvironment, true)` refused, and the handler answers
    /// `No permission to change parcel environment`. The power is
    /// [`ALLOW_ENVIRONMENT`](crate::parcels::edit::powers::ALLOW_ENVIRONMENT),
    /// bit 46.
    ///
    /// The pin's own trailing `// wrong` comment on 571 is recorded here and not
    /// acted on. What it marks is the fourth argument and not the call's shape:
    /// the argument order as written matches
    /// `Scene.Permissions.CanEditParcelProperties`'s signature
    /// (`Scene.Permissions.cs` 942-954) exactly — the agent id first, the land
    /// object second, the power third and `allowManager` fourth — and the tree's
    /// other 32 call sites order the same four the same way. 1410 drops
    /// `allowManager` and hands `GenericParcelOwnerPermission` a hardcoded
    /// `false` (TB233, filed at
    /// `docs/plans/PHASE5-LAND-ESTATES-GROUPS.md` section 7, whose question 11
    /// there and `docs/found/Q705.md`'s own row both name 571 as one of the call
    /// sites the drop bites), so 571's `true` admits no estate manager that 1405's
    /// own signature offers. The port reproduces the call as written and asks it
    /// of the agent and the parcel 564 resolved, which is the same parcel 576
    /// reads.
    Right,
}

/// What the gate half of `SetEnvironmentSettings` 721-807 answers.
///
/// Its order at the front is the **opposite** of [`EnvironmentCapsWrite`]'s: the
/// estate gate 729-733 runs before the presence test 735-740, so a caller whose
/// `CanIssueEstateCommand` answer is false is refused by the cap layer and never
/// reaches this door. What is here starts at 735.
///
/// 742-746's `sp.Environment is not null` has **no counterpart here and none is
/// owed**. `ScenePresence.Environment` is not a field this port's presence map
/// holds, and [`crate::frame::Scene::environment_caps_read`]'s own comment
/// records the four
/// writers in the tree for the gets — `MakeChildAgent` (`ScenePresence.cs` 1778)
/// clearing it, and `osReplaceAgentEnvironment` (`OSSL_Api.cs` 6209, 6228, 6233)
/// writing it, three of those writing null and the one value-carrying writer
/// being a script call Ferroan does not serve yet. The setter's test therefore
/// always falls through exactly as the gets' do, and a viewer wearing a forced
/// environment is admitted to 754's body rather than refused at 744. No field is
/// invented for it: the omission is the same one, and inventing a field here
/// would make the two handlers disagree about a state neither can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentCapsRegionWrite {
    /// 754's `try` runs: the viewer is present and stands on no parcel that
    /// carries a cell of its own. The body builds a fresh [`ViewerEnvironment`]
    /// from the request stream (756, 776-777) and stores it with 779's
    /// `StoreOnRegion`, which is the environment module's slot and not this
    /// map's — so nothing here is stored and [`Self::Open`] answers only that
    /// the body may run.
    ///
    /// 767-774's refusal of a body that is not an LLSD array is **not** answerable
    /// here and is not owed here: it is a property of the deserialised stream and
    /// not of any state the frame holds, and this door runs before the region has
    /// read one. [`Self::Open`] therefore leaves 767-774 standing between it and
    /// 779's store, and the bound the deserialisation owes is the region's.
    Open,
    /// 735-740: `GetScenePresence` answered null, or answered a child agent or
    /// an NPC, and all three take this one answer. The pin answers 404 at 738
    /// and `return`s at 739 — before its error block at 796, with `fail_reason`
    /// still the empty string 727 initialised — so this is the one refusal with
    /// no body at all, and the cap layer answers the status, not an LLSD map.
    Absent,
    /// 748-753: the parcel the viewer stands on has its own cell, so
    /// `LandData.Environment is not null` at 749 and the handler answers `The
    /// parcel where you are has own environment set. You need a updated viewer
    /// to change environment`. The lookup is `GetLandObject` of the viewer's own
    /// `AbsolutePosition` (748), resolved the way [`EnvironmentCapsParcel::AtPosition`]
    /// resolves 696-697's.
    Cell,
}

/// `LandObject.StoreEnvironment` 2152-2168's answer for a **value** cell: the
/// value-carrying twin of [`EnvironmentCapsDeleteOutcome`], produced by 625's
/// `lchannel.StoreEnvironment(VEnv)` where the delete's is produced by 434's
/// `land.StoreEnvironment(null)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvironmentCapsParcelStore {
    /// 2152-2161 ran: the parcel was found and the cell assigned. `false` is
    /// `GetLandObject` answering null or a land object whose `LandData` is null,
    /// which the gate already refused as [`EnvironmentCapsWrite::Parcel`] at
    /// 565 — so the setter never reaches this door with `false`, and the field
    /// is the pin's own `if` at 432 and 565 kept rather than a second test.
    pub found: bool,
    /// 2163's version comparison: the cell or the version moved, so 2165's
    /// `UpdateLandObject` and 2166's `SendLandUpdateToAvatarsOverMe` ran.
    ///
    /// A value cell always moves it, because 2160's `++LandData.EnvironmentVersion`
    /// writes a version the parcel did not hold at 2154's read — even the wrap
    /// at `i32::MAX`, which lands on `i32::MIN` and still compares unequal. 2163
    /// therefore has a false branch only on the null half, which is why the
    /// setter's walk runs on every store and the delete's runs only where the
    /// parcel had something to clear.
    pub moved: bool,
}
