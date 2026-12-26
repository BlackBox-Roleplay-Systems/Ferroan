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
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (UpdateEnvTime 931-939, UpdateClientsSunTime 941-984,
//       OnAvatarEnteringNewParcel 916-929, the estate gate 921 and the
//       `0x8000` branch 926, the lookups 987-994 and 997-1004 and the
//       day-fraction getter 1013-1018 they read through)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendViewerTime 3350-3365, the packet both forms ride)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (ForEachRootScenePresence 1449-1466, the root filter the walk runs over)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (GetNumberOfClients 5963-5966, the empty-region return at 943)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (the `Environment` setter 91-111 and `MakeChildAgent`'s clear at 1778,
//       two of the four writers of the field 954-955 tests)
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//     (osReplaceAgentEnvironment 6195-6238, the field's other three writers at
//       6209, 6228 and 6233, and the only one of the four that writes a value)
//   Source/OpenSim.Framework/Util.cs
//     (GetTimeStamp 3678-3681, the gate's clock; UnixTimeSinceEpochSecs
//       1136-1140, the day fraction's; UnixTimeSinceEpoch_uS 1150-1154, the
//       packet's first field)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (AddRegion 152-182 subscribing `OnAvatarEnteringNewParcel` at 169 and
//       EventManagerOnClientMovement 536-554 raising the trigger at 550-551 — the
//       order the parcel-entry handler runs in, and the one this file's call
//       site reproduces)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The viewer-time delivery's frame half (Q569e, P5.80e): the 2.5 s gate's
//! caller on the frame tick, the walk over the viewers that follows it, and
//! the parcel-entry handler the region's movement note raises. The arithmetic
//! — the gate's clock, the four-branch remap, the packet — is
//! [`crate::viewer_time`], and `frame.rs` carries only the `mod` line, the
//! [`Request::ViewerDelivery`] variant, its arm and the parcel-crossing call
//! site inside `note_parcel_crossings`, while the tick's is `run.rs`'s.
//!
//! **The gate runs on the region's clock and the pin's field owns it.**
//! `m_framets` (73) stays on [`EnvironmentModule`](crate::EnvironmentModule)
//! because that is where the pin declares it and where its two resets
//! (205, 241) live, and
//! [`advance_framets`](crate::EnvironmentModule::advance_framets) is the whole
//! of 934 and 937. The frame thread reads it through the guard Q803's door
//! already exposes, and the guard is taken only once the region has a viewer —
//! see the hoist below.
//!
//! **One hoist, and it is the only divergence.** The pin runs the gate first
//! and the empty-region return inside `UpdateClientsSunTime` (943-944), so an
//! unpopulated region still advances `m_framets` every 2.5 s. This file checks
//! `viewers.is_empty()` first and returns without touching the module, which
//! is what makes the delivery cost the frame nothing when no viewer is there
//! — no guard, no lock, no parse — and it means a region that has been empty
//! past the gate hands the first viewer its sun time on the next tick instead
//! of within 2.5 s of the last unpopulated one. The packet a viewer receives is
//! the same either way and the pin's own arrival time inside that window is not
//! determined by anything a viewer can observe, so this is the decision
//! [docs/found/Q569e.md](../../../../docs/found/Q569e.md) records and not a
//! defect this port introduces.
//!
//! **The three presences the pin skips have no counterpart here.** `IsDeleted`
//! and `IsInTransit` (950) are not state this frame holds — Q569d's walk
//! records the same two for the same reason — and `IsNPC` (950) seats no
//! viewer, so an NPC never reaches the word: `viewer_order` iterates the
//! viewers map and a presence with no open circuit answers
//! [`is_open`](Scene::is_open)'s false. `sp.Environment` (954-955) is the one
//! the pin's null test reads first and the one this port cannot read. The field
//! has four writers in the tree — `MakeChildAgent` (`ScenePresence.cs` 1778)
//! and `osReplaceAgentEnvironment` (`OSSL_Api.cs` 6209, 6228 and 6233) — and
//! three of the four write `null`, so the one that can make the test pass is
//! 6228, a script call and not a region path; `MakeChildAgent` is a region
//! path and only clears, undoing what 6228 set and never setting anything
//! itself. The test therefore always falls through here and the walk goes to
//! `GetEnvironment` for every viewer.
//! [docs/found/Q569e.md](../../../../docs/found/Q569e.md) records that too,
//! with the field it will need when Q569f lands.
//!
//! **The day fraction reads one instant per delivery.** `GetDayFractionTime`
//! (1013-1018) takes `Util.UnixTimeSinceEpochSecs` inside the method and so
//! reads a fresh one per viewer; [`Scene::wall_now`] is the frame's one reading
//! and this walk hands it to every viewer, as Q461's sun rows and Q462's three
//! environment names already do through
//! [`get_day_fraction_time`](crate::EnvironmentModule::get_day_fraction_time)'s
//! `now` parameter. The two readings inside one delivery are microseconds apart
//! and the fraction they produce differs only where a day length is short
//! enough for a microsecond to move the quotient's last bit.

use super::*;

use crate::light_share::{VIEWER_ADV_ENV, ViewerCapsState, viewer_caps_word};
use crate::viewer_time::{
    ViewerDelivery, advanced_sun_phase, gate_clock, legacy_sun_phase, unix_micros,
    viewer_time_message,
};
use ferroan_scripting::unix_time_since_epoch_secs;

impl TerrainFrame {
    /// Install the region's viewer-time wiring (Q569e): the two closures the
    /// per-tick delivery needs and the scene crate cannot build, as
    /// [`RefreshSpec`](crate::light_share::RefreshSpec)'s two fields are for
    /// Q569d's walk. The region calls this once at startup, before logins,
    /// beside [`set_environment_module`](TerrainFrame::set_environment_module)
    /// — the pin's `OnFrame` attachment at 208 and the event queue at 928 are
    /// both resolved by then, and a region that fans out without one has a
    /// wiring bug, as `handshake_builder`'s own field comment says.
    ///
    /// The default until then is `None`, and both the delivery and the
    /// parcel-entry handler answer it as no wiring: `RegionLoaded` reads the
    /// event queue at 130 and attaches both subscribers at 208-209, so neither
    /// exists before a region has loaded.
    pub fn set_viewer_delivery(
        &self,
        delivery: ViewerDelivery,
    ) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::ViewerDelivery { delivery, reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// `UpdateEnvTime` (931-939) and the `UpdateClientsSunTime` (941-984) it
    /// calls, on the frame tick: the pin attaches both to `OnFrame` at 208 and
    /// the tick is Ferroan's `OnFrame` (D6).
    ///
    /// The order is the pin's with the one hoist the module doc records: the
    /// empty-region return (943-944) first, because taking the guard to run a
    /// double subtraction on a region with no viewer is the cost the row's
    /// brief rules out; then the gate (933-938); then the walk (948-983).
    pub(super) fn update_env_time(&self) {
        // 943-944, hoisted. `GetNumberOfClients` is `m_clientManager.Count`
        // (Scene.cs 5963-5966), the attached viewers, and this frame's
        // counterpart of an attached viewer is an entry in `viewers`.
        if self.viewers.is_empty() {
            return;
        }
        // The two closures the walk reads (962's `GetViewerCaps` and 928's
        // queue) and the module `GetEnvironment` (997-1004) reads through.
        let Some(delivery) = self.viewer_delivery.as_ref() else {
            return;
        };
        let Some(shared) = self.environment.clone() else {
            return;
        };
        // 933: `Util.GetTimeStamp()`, read once and used by both 934 and 937.
        let now = gate_clock();
        // The guard is held across the walk, which reads the module's stored
        // row and default for every viewer; `blocking_lock` and not a mutable
        // variant, as Q462's two setters record — tokio's `Mutex` has no
        // `blocking_lock_mut`, and the guard's own `DerefMut` is what makes
        // `advance_framets`'s write at 937 possible.
        let mut module = shared.blocking_lock();
        // 933-938: the gate. `false` is 935's return and leaves the clock.
        if !module.advance_framets(now) {
            return;
        }
        // The day fraction's clock (1016), one reading for the delivery.
        let wall = unix_time_since_epoch_secs(self.wall_now());
        // 948: `ForEachRootScenePresence` (SceneGraph.cs 1449-1466), whose own
        // filter drops a child agent and a deleted presence, and whose delegate
        // runs each body inside a `try`/`catch` that logs and moves on. Nothing
        // here can throw — the lookups answer `Option` and the arithmetic is
        // total — so the catch has nothing to catch, as Q569d's walk records
        // for the same loop.
        for (agent, _) in self.viewer_order() {
            if !self.is_root(&agent) {
                continue;
            }
            if !self.is_open(&agent) {
                continue;
            }
            self.send_viewer_time(&agent, &module, delivery, wall);
        }
    }

    /// One viewer's leg of the walk (948-983): the environment, the day
    /// fraction, the word, the branch and the packet.
    fn send_viewer_time(
        &self,
        agent: &Uuid,
        module: &tokio::sync::MutexGuard<'_, crate::EnvironmentModule>,
        delivery: &ViewerDelivery,
        wall: f64,
    ) {
        // 953-957: the position, then `sp.Environment` where it is not null and
        // the lookup where it is. The left side has no counterpart here (the
        // module doc records why), so the lookup is the whole of the choice; a
        // module that has not loaded answers `None`, where the pin's
        // `GetDayFractionTime(null)` would throw, so the walk goes on.
        let Some(position) = self.presences.get(agent).map(|avatar| avatar.pose.position) else {
            return;
        };
        let Some(environment) = self
            .parcels
            .as_ref()
            .and_then(|parcels| module.get_environment_at(parcels, position[0], position[1]))
        else {
            return;
        };
        // 959: `GetDayFractionTime(VEnv)` (1013-1018).
        let day_frac = module.get_day_fraction_time(&environment, wall);
        // 961-964: `client.GetViewerCaps()` and the `0x8000` test.
        let word = self.delivery_word(agent, delivery);
        if word & VIEWER_ADV_ENV != 0 {
            // 964-968: the advanced form, whose whole arithmetic is 966's
            // multiply and whose packet leaves on the same call as the legacy
            // form's.
            self.send_viewer_packet(agent, advanced_sun_phase(day_frac));
            return;
        }
        // 970-982: the legacy form's remap, clamp and multiply, then the same
        // packet. The two branches share one send because the pin's two
        // `SendViewerTime` calls (966 and 982) differ only in the phase.
        self.send_viewer_packet(agent, legacy_sun_phase(day_frac));
    }

    /// `client.SendViewerTime(Vector3.Zero, sunphase)` (966, 982): the packet
    /// [`crate::viewer_time::viewer_time_message`] builds, with the
    /// microsecond reading `SendViewerTime` takes at 3354 per call and not once
    /// per delivery, so two viewers in one walk carry the two instants the pin
    /// gave them.
    fn send_viewer_packet(&self, agent: &Uuid, sun_phase: f32) {
        let message = viewer_time_message(unix_micros(self.wall_now()), sun_phase);
        self.send(agent, AvatarPacket::ViewerTime(Box::new(message)));
    }

    /// `client.GetViewerCaps()` (925, 962) for the installed wiring: the same
    /// three inputs [`Scene::viewer_word`] reads for Q569d's spec — the feed's
    /// handshake flags, the region's viewer-cache setting and the caps
    /// registration — and the same builder. The two are written out twice
    /// because the spec-shaped word takes its registration from a per-call
    /// closure and this one from the installed pair, and folding them would put
    /// Q569d's reviewed walk behind this row's install.
    fn delivery_word(&self, agent: &Uuid, delivery: &ViewerDelivery) -> u32 {
        // Both doors reach this with the viewer attached: the walk iterates the
        // viewers map and the parcel-entry handler gates on `is_open`. The
        // fallback is the no-registration word for a client that has none,
        // which neither produces.
        let (base, state) = match self.viewers.get(agent) {
            Some(viewer) => (viewer.link.feed.handshake_flags(), (delivery.caps)(*agent)),
            None => (0, ViewerCapsState::none()),
        };
        viewer_caps_word(base, self.interest.viewer_cache, &state)
    }

    /// `OnAvatarEnteringNewParcel` (916-929), raised from the parcel crossing
    /// the region's movement note detects. The pin raises the trigger from
    /// `LandManagementModule.EventManagerOnClientMovement` (536-554, the raise
    /// at 550-551) and the module subscribes at 209; Ferroan's
    /// [`note_parcel_crossings`](super::note_parcel_crossings) is both the
    /// raiser and the subscriber, so the call site is inside that loop.
    ///
    /// **The gates are the pin's and in the pin's order.** 918's
    /// `sp.Environment is not null || sp.IsNPC` has no counterpart to read —
    /// the module doc records why the first half is unreachable here — and the
    /// second half is answered structurally: an NPC seats no viewer, so it is
    /// absent from `viewers` and `is_open` refuses it. 921 reads the live
    /// estate model, [`region_info`](Scene::region_info)'s `estate` half, whose
    /// `allow_environment_override` is `EstateSettings.AllowEnvironmentOverride`
    /// (`EstateSettings.cs` 243, over the misspelled field at 242) and is false.
    /// 926 is the same `0x8000` test the walk's advanced branch makes, and 928
    /// is the event the walk's `0x4000` branch queues: `WindlightRefreshEvent`
    /// with the pin's literal `1` for the interpolation, on the viewer's own
    /// queue, and a refusal is dropped as the pin drops it.
    pub(super) fn avatar_entering_new_parcel(&self, agent: Uuid) {
        // 918: structural, both halves.
        // 921: `!m_scene.RegionInfo.EstateSettings.AllowEnvironmentOverride`.
        if !self.region_info.estate.allow_environment_override {
            return;
        }
        // 924-925: the client and its word. A presence with no open circuit has
        // no client to ask, and the pin's null `ControllingClient` would throw
        // at 925 — the silent return Q569d's forced form answers the same way.
        if !self.is_open(&agent) {
            return;
        }
        let Some(delivery) = self.viewer_delivery.as_ref() else {
            return;
        };
        if self.delivery_word(&agent, delivery) & VIEWER_ADV_ENV != 0 {
            // 926: an advanced viewer is told the sun time by the tick's walk
            // and needs no refresh event.
            return;
        }
        // 928: `m_eventQueue.WindlightRefreshEvent(1, client.AgentId)`. The pin
        // ignores the answer; so does this.
        let _ = (delivery.event_sink)(agent, 1);
    }
}
