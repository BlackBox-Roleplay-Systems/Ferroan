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
//     (WindlightRefresh 259-288, WindlightRefreshForced 290-316,
//       SendLightShare 908-914)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (ForEachRootScenePresence 1449-1466)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (GetViewerCaps 13746-13786, the word the branches read; SendGenericMessage
//       1335-1408, the packet SendLightShare rides)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleRegionInfoRequest 1894-1920, the estate call this row records as
//       pending under P5.13b)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (SendLandUpdateToClient 989-992, what the forced form's land update
//       runs: it calls SendLandProperties(0, false, 0, client) at 991, whose
//       sequence fold is 509-519)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The refresh walks' frame half (Q569d): [`TerrainFrame::windlight_refresh`]
//! posts one spec to the frame thread and
//! [`Scene::windlight_refresh`] runs `WindlightRefresh` (259-288) or
//! `WindlightRefreshForced` (290-316) against it, branching on the caps word
//! [`viewer_caps_word`](crate::light_share::viewer_caps_word) builds per viewer.
//!
//! The walk's skips are structural. `ForEachRootScenePresence`
//! (SceneGraph.cs 1449-1466) filters `IsChildAgent || IsDeleted` and wraps
//! each delegate in a try/catch; Ferroan's root filter is
//! [`is_root`](Scene::is_root) over the same map, the frame holds no
//! deleted-presence state (scene_state.rs's teleport door records why), the
//! per-presence catch has nothing to catch — the walk's own bodies are total —
//! and a presence the delegate would throw on (a null `ControllingClient`)
//! has no viewer at all here, because a viewer seats with the circuit that
//! makes it one. In transit is not represented (frame.rs's crossing note) and
//! an NPC seats no viewer (the NPC create's own test), so neither reaches the
//! walk; `!client.IsActive` is [`is_open`](Scene::is_open), the circuit the
//! `UseCircuitCode` opened.
//!
//! The three branches (274-286, 301-315):
//!
//! - `0x8000` (`ViewerFlags.AdvEnv`): the walk calls the estate's
//!   `HandleRegionInfoRequest` when `forRegion` (274-277) and the forced form
//!   calls it unconditionally (307) — after that parcel's land update, which
//!   the forced form sends first when the parcel at the presence's position
//!   carries an environment (301-306). Ferroan has no `IEstateModule`: the row
//!   records the call as pending under the estates plan's P5.13b
//!   (`docs/plans/PHASE5-LAND-ESTATES-GROUPS.md` 323, proposed, not queued)
//!   and counts it in the report instead. The land update's guard is the
//!   parcel cell's parse: the pin's `LandData.Environment` is the cell parsed
//!   at load and a cell the pin could not parse left it null, which is the
//!   same answer the per-lookup parse gives (the module doc records the fold).
//! - `0x4000` (`ViewerFlags.WLEnv`): `m_eventQueue.WindlightRefreshEvent`
//!   (280, 310), which the spec's sink carries — the entry
//!   `ferroan_client::windlight_refresh_event` builds at
//!   `EventQueueGetHandlers.cs` 453-458 and the region enqueues on the
//!   viewer's own queue.
//! - else: `SendLightShare` (908-914) — `Windlight` with the block, or
//!   `WindlightReset` with none for the null or empty list. The block rides
//!   the spec precomputed (`MakeLightShareData` 857-906 has no side effect
//!   and the pin's `ls ??=` builds one list per walk); the packet is the
//!   pin's hand-built 261, which the circuit stamps and sends plain.
//!
//! The word's handshake base is the viewer's own `m_viewerHandShakeFlags`
//! (`LLClientView.cs` 9309), which Ferroan's feed holds from the
//! `RegionHandshakeReply` (inbound.rs's `HandshakeReply`, mirroring 9311-9323)
//! and which starts at `0x7` where the pin starts at 0 — a divergence the
//! `Viewer::cache_empty` field records for the culling path: bits 0-2 are the
//! only ones it moves and the walk branches on bits 14-15, which neither the
//! culling seed nor a reply sets. `m_supportViewerCache` (558) is the
//! region-wide `Scene.interest.viewer_cache`.

use super::*;

use crate::light_share::{
    RefreshReport, RefreshSpec, VIEWER_ADV_ENV, VIEWER_WL_ENV, ViewerCapsState, viewer_caps_word,
};
use ferroan_protocol::msgs::{GenericMessage, generic_message::ParamList};
use ferroan_protocol::str_field;

impl TerrainFrame {
    /// One light-share refresh (Q569d): `EnvironmentModule.WindlightRefresh`
    /// (259-288) or `WindlightRefreshForced` (290-316), on the spec the
    /// region's push builds. The answer is the
    /// [`RefreshReport`](crate::light_share::RefreshReport) the walk ran.
    ///
    /// The refresh the pin runs inline on its own thread, this frame runs on
    /// the frame thread like every scene mutation (D6): the region posts the
    /// spec after the environment store answered, so the walk reads the state
    /// the store left, as the pin's inline call reads it mid-store.
    pub fn windlight_refresh(
        &self,
        spec: RefreshSpec,
    ) -> Result<Pending<RefreshReport>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::WindlightRefresh { spec, reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// The walk, on the frame thread. `forced` is the pin's
    /// `WindlightRefreshForced` (290-316) for one presence; `None` is the
    /// `ForEachRootScenePresence` walk (261-288).
    pub(super) fn windlight_refresh(&mut self, spec: &RefreshSpec) -> RefreshReport {
        let mut report = RefreshReport::default();
        if let Some(agent) = spec.forced {
            // 294-296: the one presence's client, skipped when it is not
            // active. The pin throws on a null client here; Ferroan has no
            // null client — a presence without an open circuit answers the
            // same silent return the walk's inactive arm does.
            if self.is_open(&agent) {
                report.walked += 1;
                self.dispatch_viewer(agent, spec, &mut report, true);
            }
            return report;
        }
        for (agent, _) in self.viewer_order() {
            // `ForEachRootScenePresence` (SceneGraph.cs 1449-1466) and the
            // delegate's own guards (263-269), in the pin's order.
            if !self.is_root(&agent) {
                continue;
            }
            if !self.is_open(&agent) {
                continue;
            }
            report.walked += 1;
            self.dispatch_viewer(agent, spec, &mut report, false);
        }
        report
    }

    /// The three branches (274-286 for the walk, 301-315 for the forced form)
    /// on one viewer's word.
    fn dispatch_viewer(
        &mut self,
        agent: Uuid,
        spec: &RefreshSpec,
        report: &mut RefreshReport,
        forced: bool,
    ) {
        let word = self.viewer_word(agent, spec);
        if word & VIEWER_ADV_ENV != 0 {
            // 301-308. The forced form's land update rides first (301-306),
            // and the estate call runs unconditionally there; the walk's runs
            // only for the region (274-277).
            if forced {
                self.forced_land_update(agent, report);
            }
            if forced || spec.for_region {
                // `m_estateModule.HandleRegionInfoRequest(client)` — Ferroan
                // has no `IEstateModule` (the estates plan owns it as P5.13b,
                // proposed, not queued), so the row records the call here and
                // the report counts it.
                report.estate_pending += 1;
            }
        } else if word & VIEWER_WL_ENV != 0 {
            // 279-280 and 309-310: the windlight-refresh event on the
            // viewer's own queue. The pin ignores a refused enqueue; the
            // report counts the refusals the sink answers.
            if (spec.event_sink)(agent, spec.interpolate) {
                report.events += 1;
            } else {
                report.events_refused += 1;
            }
        } else {
            self.send_light_share(agent, spec, report);
        }
    }

    /// `client.GetViewerCaps()` (270, 299): the pin's word for this viewer,
    /// from the feed's handshake flags, the region's viewer-cache setting and
    /// the spec's caps registration.
    fn viewer_word(&self, agent: Uuid, spec: &RefreshSpec) -> u32 {
        // Both doors reach this with the viewer attached: the walk iterates
        // the viewers map and the forced form's `is_open` gate reads it. The
        // fallback is the no-registration word for a client that has none,
        // which neither door produces.
        let (base, state) = match self.viewers.get(&agent) {
            Some(viewer) => (viewer.link.feed.handshake_flags(), (spec.caps)(agent)),
            None => (0, ViewerCapsState::none()),
        };
        viewer_caps_word(base, self.interest.viewer_cache, &state)
    }

    /// `SendLightShare` (908-914): the block, or `WindlightReset` with an
    /// empty list for the null or empty parameter list. The invoice is the
    /// pin's `UUID.Random()` per send (911, 913); the agent and session ids
    /// the pin writes at 1344-1345 are the circuit's own to stamp, and the
    /// transaction id stays the pin's `UUID.Zero` (1346).
    ///
    /// The method field carries the terminating NUL the pin's own writer
    /// appends. `SendGenericMessage` (LLClientView.cs 1335-1408) writes the
    /// method with `Util.osUTF8Getbytes(method, data, pos + 1, 255, true)`
    /// at 1351 and stores the returned length at 1352, and that writer's
    /// `NullTerm` arm (Util.cs 3063-3067) appends a 0 when the last byte is
    /// not already 0 and counts it in the length it returns — so the wire
    /// carries `Windlight\0` under a length of 10 and `WindlightReset\0`
    /// under a length of 15. [`str_field`] is the project helper for that
    /// call, and the parameter block is *not* terminated: 1374-1399 copies
    /// each block raw, cut at 255, so the 249-byte light-share block keeps
    /// its own last byte.
    fn send_light_share(&self, agent: Uuid, spec: &RefreshSpec, report: &mut RefreshReport) {
        let block = spec.light_share.as_deref().unwrap_or_default();
        let (method, parameters): (&str, Vec<ParamList>) = if block.is_empty() {
            report.light_share_reset += 1;
            ("WindlightReset", Vec::new())
        } else {
            (
                "Windlight",
                block
                    .iter()
                    .map(|parameter| ParamList {
                        parameter: parameter.clone(),
                    })
                    .collect(),
            )
        };
        let mut message = GenericMessage::default();
        message.method_data.method = str_field(method);
        message.method_data.invoice = Uuid::new_v4();
        message.param_list = parameters;
        self.send(&agent, AvatarPacket::GenericMessage(Box::new(message)));
        report.light_share += 1;
    }

    /// The forced form's land update (301-306): `LandChannel.GetLandObject`
    /// at the presence's position, and `SendLandUpdateToClient` when the
    /// land object's `LandData.Environment` is not null. The cell's parse is
    /// the guard, as the module doc records: a cell the pin's load-time parse
    /// refused left `LandData.Environment` null, and the per-lookup parse
    /// answers the same `None`.
    fn forced_land_update(&mut self, agent: Uuid, report: &mut RefreshReport) {
        // 301-302: `isp as ScenePresence` and its position. Every caller of
        // the forced form passes a presence it holds; the pin throws on a
        // null here, and Ferroan's walk simply reaches no position to read.
        let Some(position) = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.pose.position)
        else {
            return;
        };
        // 303: `GetLandObject(sp.AbsolutePosition.X, sp.AbsolutePosition.Y)`.
        // A region with no land loaded answers the pin's null land object.
        let Some(parcels) = self.parcels.clone() else {
            return;
        };
        let (local_id, parcel_id, environment) = match parcels.at_metres(position[0], position[1]) {
            Some(parcel) => (
                parcel.local_id,
                parcel.id,
                parcel
                    .environment
                    .as_deref()
                    .and_then(crate::viewer_environment::ViewerEnvironment::from_osd_string),
            ),
            None => return,
        };
        // 304-305: `lo.LandData.Environment is not null`.
        if environment.is_none() {
            return;
        }
        // `lo.SendLandUpdateToClient(client)` (305) — LandObject.cs 989-992,
        // which calls `SendLandProperties(0, false, 0, client)` at 991 and is
        // therefore [`deliver_notify`](Scene::deliver_notify)'s sequence-zero
        // element.
        self.deliver_notify(agent, local_id, parcel_id);
        report.land_updates += 1;
    }
}
