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
//   Source/OpenSim.Region.CoreModules/Avatar/Gods/GodsModule.cs
//     (`RequestGodlikePowers` 157-171)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (`GrantGodlikePowers` 5122-5131)
//   Source/OpenSim.Region.Framework/Scenes/GodController.cs
//     (`RequestGodMode` 213-222, which this calls through
//      [`crate::GodController::request_god_mode`])
// at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `RequestGodlikePowers` (Q858): the viewer's own god-mode toggle.
//!
//! The (257) packet reaches the region through the circuit, whose
//! `NeedValidateIDs` gate has already dropped any packet whose `AgentData`
//! agent or session is not this circuit's own, and posts one inbound slot to
//! the frame ([`super::TerrainFrame::request_godlike_powers`]). This is the
//! rest of it: the four gates, the level the viewer's controller settles on,
//! the (258) answer and the denial alert.
//!
//! Three of the pin's tests have no counterpart here and are recorded as
//! divergences in `docs/found/Q858.md`:
//!
//! * `GodsModule.cs` 164-165 compares the packet's `sessionID` with
//!   `sp.ControllingClient.SessionId`. The frame holds no session per viewer
//!   — the circuit does, and it is the same value the pin's `NeedValidateIDs`
//!   check at `LLClientView.cs` 11372 compares, so the check runs once, at
//!   the gate, and the second comparison has nothing to read.
//! * `GodsModule.cs` 161's `sp.IsDeleted` is Ferroan's missing map entry: a
//!   departure removes the presence and the viewer together, so a deleted
//!   presence is the `else { return; }` below.
//! * `GodsModule.cs` 169's `m_dialogModule != null` is a module-registry test.
//!   Ferroan has no registry; the shipped module set always loads
//!   `DialogModule`, so the test is true wherever the pin's is.
//!
//! `ScenePresence.GrantGodlikePowers` 5129-5130 reads `wasgod` — the flag
//! before the toggle — and runs `parcelGodCheck` (7396-7413) when it moved.
//! That sweep walks every presence in the region and, for the ones that hide
//! this avatar on a different parcel, sends the toggler the subject's view
//! (7408's `p.SendViewTo(this)`) when the toggler is now a god, or a kill of
//! the subject to the toggler (7410's `p.SendKillTo(this)`) when they are not.
//! It is ported as [`Scene::parcel_god_check`] below.

use super::*;

/// `GodsModule.cs` 170's text, which `SendAlertToUser` hands to
/// `SendAgentAlertMessage` (`DialogModule.cs` 94-98) and that method prefixes
/// with the "/" a non-modal message needs (`LLClientView.cs` 3237-3238).
const DENIED: &str = "Request for god powers denied";

impl Scene {
    /// `GodsModule.RequestGodlikePowers` (157-171) over
    /// `ScenePresence.GrantGodlikePowers` (5122-5131).
    ///
    /// One post, no answer: the pin's method returns `void` and the only thing
    /// a viewer hears is the (258) `GrantGodlikePowers` the controller's own
    /// `RequestGodMode` sends when the level moved, or the denial alert when
    /// it asked for god mode and did not get it.
    pub(super) fn apply_request_godlike_powers(&mut self, agent: Uuid, godlike: bool) {
        // 160-162: `GetScenePresence`, then the deleted and NPC tests. A
        // stranger's agent has no presence, which is the same refusal; an NPC
        // seats one with no circuit, so its kind is the presence field.
        // `GrantGodlikePowers` 5124-5125 tests `IsNPC` again and returns
        // before moving the controller, which this gate has already refused.
        let Some(avatar) = self.presences.get(&agent) else {
            return;
        };
        if avatar.presence == crate::npc::PresenceType::Npc {
            return;
        }
        // 5128: `GodController.RequestGodMode` (213-222), which answers the
        // level to send or nothing when the viewer was already told this one.
        // The borrow ends here so the sends below can take `&self`.
        // 5123: `wasgod` is the viewer god flag before the toggle, which
        // 5129-5130 compares to the flag after to decide whether to sweep.
        // Q858 FIX 3 and FIX 4: the mirror the region reads carries both flags,
        // so both are read after the toggle and neither is read before it.
        let (was_god, now_god, now_is_god, level, user_level) = {
            let Some(viewer) = self.viewers.get_mut(&agent) else {
                return;
            };
            let god = &mut viewer.link.god;
            let was_god = god.viewer_ui_god();
            let level = god.request_god_mode(godlike);
            // Q759 FIX 3: `m_userLevel` (GodController.cs 53, 66) is not one of
            // the two flags the toggle moves, so the mirror is written with the
            // same value here as at attach and the presence keeps one level for
            // its life, as the pin's does.
            let user_level = god.user_level();
            (
                was_god,
                god.viewer_ui_god(),
                god.is_god(),
                level,
                user_level,
            )
        };
        // Publish the new flags to the mirror the region reads.
        self.live_god_flags
            .set(agent, now_is_god, now_god, user_level);
        // 219: `SendAdminResponse(UUID.Zero, (uint)m_viewergodlevel)`, the
        // client view's own agent and session and a nil token, which the
        // circuit stamps.
        if let Some(level) = level {
            self.send(&agent, AvatarPacket::GrantGodlikePowers { level });
        }
        // Q858 FIX 2: 5129-5130's `parcelGodCheck` sweep. The pin compares the
        // viewer god flag before and after the toggle and, when it moved, sends
        // views or kills for avatars hidden on other parcels.
        if was_god != now_god {
            self.parcel_god_check(agent, now_god);
        }
        // 169-170: the request was for god mode and the viewer is still not a
        // god, so it hears why. `SendAlertToUser` (DialogModule.cs 94-98)
        // resolves the presence again and sends to its client; this agent's
        // presence is the one above, and its client is the viewer whose feed
        // the level answer went down a moment ago.
        if godlike && !now_god {
            self.send(&agent, AvatarPacket::AgentAlert(DENIED.to_owned()));
        }
    }

    /// `ScenePresence.parcelGodCheck` (7396-7413): the sweep that refreshes
    /// parcel visibility when the toggler's viewer god mode changes. For each
    /// other root presence on a different parcel that hides the toggler, send
    /// its view to the toggler if they are now god, or kill it on the toggler
    /// if they are not.
    ///
    /// Three of the pin's four skips at 7402 have a counterpart here: a
    /// deleted presence is gone from the map, the toggler is skipped by the
    /// `!=` check, and [`Scene::is_open`] covers `ControllingClient == null`
    /// and `!IsActive` in one test. The fourth, `IsChildAgent`, has no test
    /// and needs none, because a child cannot carry either field 7405 reads.
    /// `Request::MakeChild` zeroes `parcel` and `parcel_hide` (`frame.rs`
    /// 12278-12279, the pin's `ScenePresence.cs` 1796-1800 under its "we dont
    /// have land information for child"), and all five production writers of
    /// `parcel_hide = true` refuse a child before writing it —
    /// `send_parcel_at` 19539, `send_land_update_over` 20359,
    /// `recheck_parcel_flags` 21240, `stamp_arrival_parcel` 21397 and
    /// `note_parcel_crossings` 38014. A child therefore answers false at this
    /// sweep's own hide test and is passed over before a child test could
    /// matter. The sibling sweep at `kill_same_parcel_on_leaver` 21624 does
    /// carry the test, because it filters on the parcel alone and a child's
    /// `None` satisfies it; here the hide test already does.
    /// `the_toggle_sweeps_only_the_presences_that_hide_the_toggler_elsewhere`
    /// drives `Request::MakeChild` and reads what the sweep leaves.
    fn parcel_god_check(&self, toggler: Uuid, now_god: bool) {
        let Some(toggler_avatar) = self.presences.get(&toggler) else {
            return;
        };
        let toggler_parcel = toggler_avatar.parcel;

        for (other_agent, other_avatar) in &self.presences {
            // Skip the toggler itself (7402: `p == this`).
            if other_agent == &toggler {
                continue;
            }
            // Skip if no open circuit (7402: `ControllingClient == null ||
            // !ControllingClient.IsActive`).
            if !self.is_open(other_agent) {
                continue;
            }
            // 7405: `p.ParcelHideThisAvatar && p.currentParcelUUID !=
            // currentParcelID`. The subject must be hidden and on a different
            // parcel than the toggler.
            if !other_avatar.parcel_hide {
                continue;
            }
            if other_avatar.parcel == toggler_parcel {
                continue;
            }
            // 7407-7410: if the toggler is now god, send the subject's view to
            // them; otherwise kill the subject on the toggler.
            if now_god {
                self.send_view_to(*other_agent, toggler);
            } else {
                self.kill_hidden(*other_agent, toggler);
            }
        }
    }
}
