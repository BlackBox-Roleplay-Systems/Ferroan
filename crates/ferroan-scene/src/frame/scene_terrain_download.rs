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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleTerrainRequest 1858-1891: the terrain module's null check at
//       1861-1863, the in-memory `terrain.raw` save and its catch 1867-1878,
//       the null-or-empty `Terrain error` branch 1879-1883, the written alert,
//       the random Xfer key and `AddNewFile` 1885-1887 and
//       `SendInitiateDownload` 1890; the `OnRequestTerrain` subscription at
//       2352)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendInitiateDownload 6068-6075, the `AgentData.AgentID` and the two
//       `Utils.StringToBytes` file-name fields it fills; SendAlertMessage
//       3186-3192, the alert the two branches send)
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (SaveToStream 562-580 with its `SupportedHeight > MaxHeight()` gate at
//       568, the `ITerrainModule` save 1871 calls)
//   Source/OpenSim.Framework/IClientAPI.cs (the `RequestTerrain` delegate at
//     367 and the `OnRequestTerrain` event at 908)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The terrain download's frame half (Q737, P5.18e): the post
//! `TerrainFrame::request_terrain` pushes reaches this file's
//! `Scene::apply_request_terrain`, which runs `HandleTerrainRequest`
//! (`EstateManagementModule.cs` 1858-1891) against the region's own heightmap.
//! `frame.rs` carries only the `mod` line, the push wrapper and the inbound
//! post; the save, the two alerts, the Xfer registration and the opening packet
//! are here, per the row's busy-file rule.
//!
//! The handler is one synchronous pass on the frame thread, and so is this. The
//! pin's `terr != null` (1863) is the heightmap's presence: a frame with no
//! map has no terrain channel and the post is dropped, as a brush post without
//! a map paints nothing (`apply_bake_terrain`'s own guard). The save is
//! `terrain_formats::save_to_stream` over `terrain.raw`, the Q733 saver the
//! pin's `SaveToStream` reaches; a save that produces nothing — no loader
//! matched the extension or the LLRAW height gate refused the map, the answer a
//! `SaveToStream` writing no bytes gives — and a save that threw both answer the
//! pin's `Terrain error` (1879-1883), the thrown one logging as 1876 does first.
//!
//! The success path keeps the pin's order exactly: the written alert (1885)
//! before the registration, a fresh random Xfer key (1886) — the pin's
//! `(UUID.Random()).ToString()` — registered with the scene's `xfer` module's
//! `add_new_file` (1887, the Q735 engine, the first production caller of it),
//! the debug line (1889), then `SendInitiateDownload` (1890) as the
//! `AvatarPacket::InitiateDownload` the circuit frames reliable and plain on
//! the task outbox. The registration is inline, not a posted `Inbound::
//! XferAddFile`: the pin registers and sends in one call, and deferring the
//! registration to a later frame would open a window where the viewer's
//! `RequestXfer` — which the opening packet prompts — finds no file. The pin
//! ignores `AddNewFile`'s boolean, so this does too: a Ferroan bound refusal
//! reports through the diagnostics inside the module and the packet still goes
//! out, as the pin's does.
//!
//! The viewer's own file name is the one external byte the handler carries. The
//! pin fills `ViewerFilename` with the uncapped one-argument `StringToBytes`
//! (TB298's shape, [TB394](../../../../docs/tranquillity-bugs/tb394-tb298s-shape-on-the-viewers-own-terrain-file-name.md)
//! the upload sibling); Ferroan cuts it at the field's width and reports under
//! `terrain.download-name-bytes` rather than refusing, because the download's
//! own file is named by `SimFilename` — the random key registered above — and
//! the viewer name only tells that viewer what to save the bytes as, so a cut
//! costs a shortened save name and never a wrong file. The `SimFilename` is the
//! 36-byte key, never bounded. See [docs/found/Q737.md](../../../../docs/found/Q737.md).

use super::*;

use ferroan_diag::TERRAIN_DOWNLOAD_NAME_BYTES;
use ferroan_protocol::{msgs, str_field};

use crate::region_info::string_to_bytes;

/// The save's file name, the pin's literal at 1871. Its `.raw` extension
/// selects the LLRAW loader (`supported_height` 4096) in the Q733 table, the
/// same bytes the pin's `SaveToStream("terrain.raw", …)` writes.
const TERRAIN_SAVE_NAME: &str = "terrain.raw";
/// The two alert texts, the pin's literals at 1881 and 1885.
const TERRAIN_ERROR_ALERT: &str = "Terrain error";
const TERRAIN_WRITTEN_ALERT: &str = "Terrain file written, starting download...";
/// The diagnostics route the viewer-name cut is charged under.
const TERRAIN_DOWNLOAD_ROUTE: &str = "terrain-download";

impl Scene {
    /// `HandleTerrainRequest` (`EstateManagementModule.cs` 1858-1891): save the
    /// region's terrain to an in-memory `terrain.raw`, tell the viewer which of
    /// two outcomes it reached, and on success register the bytes with the Xfer
    /// engine under a fresh key and open the download. One post, no answer: the
    /// pin's handler returns nothing to its caller, and the packet gate
    /// (`LLClientView.cs` 11236) and the absence of an owner gate are the
    /// region's, run before this post.
    pub(super) fn apply_request_terrain(
        &mut self,
        agent: Uuid,
        client_filename: String,
        map: Option<&Heightmap>,
    ) {
        // 1863 `if (terr != null)`: the heightmap is the terrain channel. A
        // frame without one has no terrain to save, and the post is dropped as
        // a brush post without a map is.
        let Some(map) = map else {
            return;
        };
        // 1867-1878: the in-memory save and its catch. `terrain_formats::
        // save_to_stream` is the Q733 saver the pin's `SaveToStream` reaches;
        // `Ok(None)` is no loader or the height gate answering the way a
        // `SaveToStream` that wrote no bytes does, and `Err` is the throw 1874
        // catches. Both reach the same alert, the thrown one logging first as
        // 1876 does.
        let bytes = match crate::terrain_formats::save_to_stream(TERRAIN_SAVE_NAME, map) {
            Ok(Some(bytes)) if !bytes.is_empty() => bytes,
            // 1879 `bdata == null || bdata.Length == 0`, the no-bytes half.
            Ok(_) => {
                self.send(&agent, AvatarPacket::Alert(TERRAIN_ERROR_ALERT.to_owned()));
                return;
            }
            // 1874-1877: the save threw. The pin logs the scene, the client and
            // the message, sets `bdata = null`, and falls to the same alert;
            // Ferroan logs the region and the agent it has and the loader's own
            // error, then sends it.
            Err(error) => {
                tracing::error!(
                    "terrain-download: could not save the terrain of {} for {agent}: {error}",
                    self.region_info.sim_name
                );
                self.send(&agent, AvatarPacket::Alert(TERRAIN_ERROR_ALERT.to_owned()));
                return;
            }
        };
        // 1885: the written alert before the registration, the pin's order.
        self.send(
            &agent,
            AvatarPacket::Alert(TERRAIN_WRITTEN_ALERT.to_owned()),
        );
        // 1886: `(UUID.Random()).ToString()`, a fresh key per download.
        let xfername = Uuid::new_v4().to_string();
        // 1887: `Scene.XferManager.AddNewFile(xfername, bdata)`. The pin reads
        // its own clock inside `AddNewFile` (159) and ignores the result, as
        // this does; a Ferroan bound refusal reports inside the module.
        self.xfer.add_new_file(&xfername, bytes, scene_now_ms());
        // 1889: the pin's debug line.
        tracing::debug!(
            "terrain-download: sending terrain for region {} to {agent}",
            self.region_info.sim_name
        );
        // 1890: `SendInitiateDownload(xfername, clientFileName)`
        // (`LLClientView.cs` 6068-6075). The requesting agent rides
        // `AgentData.AgentID`; the registered key and the viewer's own name
        // fill the two `Variable 1` fields, the viewer's own cut at its width
        // and reported under `terrain.download-name-bytes` as the module doc
        // records.
        let mut packet = msgs::InitiateDownload::default();
        packet.agent_data.agent_id = agent;
        packet.file_data.sim_filename = str_field(&xfername);
        packet.file_data.viewer_filename = string_to_bytes(
            &client_filename,
            TERRAIN_DOWNLOAD_NAME_BYTES,
            TERRAIN_DOWNLOAD_ROUTE,
        );
        self.send(&agent, AvatarPacket::InitiateDownload(Box::new(packet)));
    }
}
