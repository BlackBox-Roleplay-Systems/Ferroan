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
// Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs at
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a has no licence header.
// LICENSE.txt at that revision says OpenSimulator-originated code is BSD
// (Copyright (c) Contributors, http://opensimulator.org/, the notice above)
// and new Tranquillity files are MPL-2.0:
//
// Copyright (c) 2025 Utopia Skye LLC
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The file's history in Tranquillity starts in 2023, so which of the two
// applies is not certain. This port keeps both, as
// `crates/ferroan-region/src/experience_caps.rs`'s header does for the same
// source file. Both allow the port to form part of Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs
//     (`ACCESS_LIST_ALLOWED` 649 and the two hard-coded reason ints at 704)
//     OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q721's (P5.52a) seam over the region's experience permission cache, and the
//! three constants the frame's revocation walk carries.
//!
//! The pin's `ExperienceModule` owns `m_ExperiencePermissions` (25) and reads
//! it inside every [`UpdateScriptExperiencePerms`](crate::Scene) call, at 664.
//! Ferroan's counterpart of that dictionary is
//! [`PermissionCache`](https://docs.rs/ferroan-region), which lives one crate
//! up in `crates/ferroan-region/src/experience.rs` because the caps chain and
//! the login path share it (Q644). `ferroan-scene` cannot name that crate — the
//! dependency runs the other way — so the walk reads the cache through the one
//! method trait below, installed on the frame the way
//! [`EstateExperienceDoor`](crate::EstateExperienceDoor) and
//! [`AccountNames`](crate::AccountNames) are installed.
//!
//! A trait and not a copy of the answers. The three writers of the pin's
//! dictionary are the connect fill (113–116), `SetExperiencePermissions`
//! (367–387) and `ForgetExperiencePermissions` (389–404), and a mirror in the
//! scene would have to be kept level with all three by a region that is not
//! looking; a read goes to the one place the answers live and cannot fall out
//! of step with them. The cost is that the frame thread asks a region-side
//! object, which is what [`AccountNames`] already does and what the pin does
//! too: its trigger runs on whichever thread raised it and 664 is a dictionary
//! read on that thread.
//!
//! The walk itself is `frame/scene_experience_revoke.rs`, which holds the port
//! of `UpdateScriptExperiencePerms` (656–699) and `EndExperienceGrant`
//! (701–719).

use uuid::Uuid;

/// The region's experience permission cache, as the frame's revocation walk
/// reads it (Q721).
///
/// `ExperienceModule.cs` 664 reads the agent's `true` rows out of
/// `m_ExperiencePermissions` and 666 intersects them with the estate's and the
/// parcel's lists, so one agent's allowed set is the whole of what the walk
/// needs from the cache. That is also
/// [`GetAllowedExperiences`](ExperienceModule.cs) 406–421, the read Q644
/// already ports as
/// [`ExperienceClient::allowed_experiences`](ferroan_region::ExperienceClient::allowed_experiences),
/// in entry order and empty for an agent the cache never saw — which is the
/// pin's `Enumerable.Empty<UUID>()` at 664's false branch.
pub trait ExperienceAllowed: Send + Sync + 'static {
    /// The agent's allowed Experience ids, in the cache's entry order, and
    /// empty for an agent it never saw.
    fn allowed_experiences(&self, agent: Uuid) -> Vec<Uuid>;
}

/// `ExperienceModule.cs` 675's hard-coded grant mask, `408628`, which the pin's
/// own comment at 674 calls out as needing a constant: "Todo: fix the enum and
/// make a constant for the perm mask". The two writers of that mask in the pin
/// are the experience permission request's allowed branch
/// (`LSL_Api.cs` 19003–19006) and `handleScriptExperienceAnswer`
/// (19057–19067), both inside the reach P4.G5.2 (Q444) owns and this row is
/// barred from; [docs/found/Q721.md](../../../docs/found/Q721.md) records what
/// the recording and the tests put in its place.
///
/// The test at 675 is an equality and not a mask, so an item holding a grant
/// with one bit more or one bit less than this is not an Experience grant on
/// the parcel path — and branch 2 at 682–683 is what catches those, on the
/// block path alone.
pub const EXPERIENCE_GRANT_MASK: i32 = 408_628;

/// `ExperienceModule.cs` 704's `via_agent`-true reason, the pin's comment
/// naming it `ScriptBaseClass.XP_ERROR_NOT_PERMITTED`: the avatar blocked the
/// experience from the experience profile (652–654's doc).
pub const XP_ERROR_NOT_PERMITTED: i32 = 4;

/// `ExperienceModule.cs` 704's `via_agent`-false reason, the pin's comment
/// naming it `ScriptBaseClass.XP_ERROR_NOT_PERMITTED_LAND`: the avatar entered
/// a parcel where the experience is not allowed.
pub const XP_ERROR_NOT_PERMITTED_LAND: i32 = 17;

#[cfg(test)]
mod tests {
    use super::*;

    /// The three constants are the pin's literals and not round numbers a
    /// typo would hide behind. 408628 is the mask 675 compares for equality,
    /// and the two reasons are the pair 704 chooses between.
    #[test]
    fn the_three_constants_are_the_pins() {
        assert_eq!(EXPERIENCE_GRANT_MASK, 408_628);
        assert_eq!(EXPERIENCE_GRANT_MASK as u32, 0x0006_3C34);
        assert_eq!(XP_ERROR_NOT_PERMITTED, 4);
        assert_eq!(XP_ERROR_NOT_PERMITTED_LAND, 17);
        assert_ne!(XP_ERROR_NOT_PERMITTED, XP_ERROR_NOT_PERMITTED_LAND);
    }

    // 664's false branch is not asserted here, and this file cannot assert it:
    // an `ExperienceAllowed` a test declares for this trait is the test's own
    // answer to itself, so `Empty::allowed_experiences` returning `Vec::new()`
    // and asserting it is empty exercises no production code and stays green
    // under any mutation of the walk. The branch is the frame's — a scene with
    // no cache installed reads `unwrap_or_default()` at
    // `experience_allowed_set` and so fails 666 for every id — and
    // `a_frame_with_no_cache_installed_revokes_every_grant_on_the_next_entry`
    // in `frame/tests/experience_revoke.rs` drives the walk and reads the
    // cleared words. The region's own implementation is
    // `ExperienceClient` in `crates/ferroan-region/src/experience.rs`, which
    // this crate cannot name: the dependency runs the other way.
}
