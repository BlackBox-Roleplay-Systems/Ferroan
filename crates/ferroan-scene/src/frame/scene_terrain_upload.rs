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
//     (the `TerrainUploader` place at 63; `AbortTerrainXferHandler`
//       1721-1731; `HandleTerrainApplication` 1733-1787 with its four catches;
//       `TerrainUploadIdle` 1793; `MaxTerrainFileSize` 1799-1803;
//       `DropTerrainUploader` 1805-1813; `HandleTerrainUploadFailure`
//       1815-1824; `HandleUploadTerrain` 1826-1856 with its stale-place check,
//       its start and its one-upload-at-a-time refusal; the two subscriptions
//       at 2352-2353)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateTerrainXferHandler.cs
//     (the machine `crate::xfer_upload` already holds, Q736: `RequestStartXfer`
//       78-82, `XferReceive` 87-151, `SendCompleteMessage` 153-156)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (the `terrain` case's `upload filename` arm 11252-11255;
//       `HandleSendXferPacket` 10354-10358; `HandleAbortXfer` 10366-10370;
//       `SendAlertMessage` 3186-3192; `SendXferRequest` 6047-6057;
//       `SendConfirmXfer` 6059-6066; `SendAbortXferPacket` 3040-3060)
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (`LoadFromStream` 440-443 and 450-478, the load and the merge the pin
//       runs under one `lock(m_scene)`)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The terrain upload's frame half (Q738, P5.18g): the posts
//! [`TerrainFrame::upload_terrain`], [`TerrainFrame::xfer_upload_packet`] and
//! [`TerrainFrame::abort_terrain_upload`] push reach this file, which runs
//! `HandleUploadTerrain` (`EstateManagementModule.cs` 1826-1856), the route
//! `HandleSendXferPacket` (`LLClientView.cs` 10354-10358) makes into
//! `XferReceive` (87-151), `AbortTerrainXferHandler` (1721-1731) and
//! `HandleTerrainApplication` (1733-1787) against the region's own heightmap.
//! `frame.rs` carries only the `mod` line, the push wrappers and the inbound
//! posts; the place, the alerts, the hand-off and the merge are here, per the
//! row's busy-file rule.
//!
//! [`crate::xfer_upload`] is the machine the pin's `EstateTerrainXferHandler`
//! is, and it holds no clock, sends nothing and routes nothing (its own doc,
//! 87). What this file adds is the three things around it: the place
//! (`TerrainUploader`, 63) with the viewer it belongs to and its last-activity
//! stamp, the four ways the place is freed, and the load.
//!
//! The load is the one part the pin runs inside the same call and Ferroan
//! cannot. `HandleTerrainApplication` decodes and merges under `lock(m_scene)`
//! on the thread that received the last packet (1750-1751, `TerrainModule`
//! `LoadFromStream` 450-478), and an uploaded `.raw` of the largest region the
//! pin admits is 218,169,344 bytes (`MaxTerrainFileSize` 1799-1803), so decoding
//! one there would hold that thread for the length of the decode. Ferroan's
//! frame thread does no such work (D6), so the file goes to the region's decode
//! worker as a [`crate::TerrainDecodeJob`], the worker runs
//! [`crate::terrain_formats::decode_from_stream`] — the load half of `LoadFromStream`
//! lifted out, with the same selection rule and the same refusals — and posts
//! the channel back, which [`Scene::apply_terrain_decoded`] merges and answers.
//!
//! A broken or cut-off file leaves the old ground exactly as it was, and that is
//! the pin's own ordering rather than a Ferroan guard: 461 assigns the channel
//! from the loader and 462 merges it, so a loader that throws at 461 never
//! reaches the merge, and `decode_from_stream` refusing before it writes anything is the
//! same guarantee expressed as a type. The region keeps running whatever the
//! file was.
//!
//! The merge taints every cell it changes (`Heightmap::assign_cell`, Q624), so
//! the changed ground reaches every viewer in the region and is stored by the
//! two passes the frame loop already runs — `terrain_check` every
//! `TERRAIN_CHECK_EVERY_FRAMES` frames, `terrain_tick` every
//! `UpdateTerrainEveryNFrames` — and this file sends no `LayerData` and writes
//! no row.
//!
//! The place is freed when the file is complete, at 1737-1739's point and for
//! 1737-1739's reason: the pin frees it before it loads, so an abort arriving
//! during the load finds `TerrainUploader` null and does nothing (1725), and
//! holding the place across an asynchronous hand-off would send that viewer an
//! abort alert for an upload that had already completed. The cost is that a
//! second upload begun inside one decode can complete before the first is
//! answered, and the one-job queue refuses it under `region.terrain-decode-jobs`
//! rather than queueing it without bound; the file is at most
//! [`crate::xfer_upload::MAX_UPLOAD_BYTES`] and the ground is untouched by a
//! refusal. [docs/found/Q738.md](../../../../docs/found/Q738.md) records both.

use super::*;

use ferroan_diag::REGION_TERRAIN_DECODE_JOBS;

use crate::xfer_upload::{BeginRefusal, UploadedFile, XferUpload, XferUploadReply};

/// `TerrainUploadIdle` (1793), in milliseconds: an upload that has received
/// nothing for this long is given up when the next one asks. The pin states the
/// reason in its own comment — "its viewer left or stopped sending, and it would
/// keep every other upload out until the region restarts" — which is the rule
/// [`Scene::upload_is_stale`] runs.
///
/// `pub(super)` and not private because the bound's own boundary is witnessed
/// from `frame/tests/terrain_upload.rs`, which ages a place past it: a copy of
/// the figure in that file would keep passing when this one moved.
pub(super) const TERRAIN_UPLOAD_IDLE_MS: i64 = 2 * 60 * 1000;
/// The floor of `MaxTerrainFileSize` (1801), `16L << 20`: the smallest figure
/// the expression returns, and the one an ordinary region's `13 * points` does
/// not reach.
const TERRAIN_MAX_FLOOR_BYTES: i64 = 16_i64 << 20;
/// The term `MaxTerrainFileSize` (1801) adds to the larger of the file's own
/// figure and the floor.
const TERRAIN_MAX_HEADER_BYTES: i64 = 65_536;
/// The bytes a point costs in `MaxTerrainFileSize`'s `13 * points` (1801), the
/// same thirteen `LLRAW.cs` 233-245 writes a point.
const TERRAIN_BYTES_PER_POINT: i64 = 13;
/// The pin's alert texts, byte-exact: 1853's busy refusal, 1728's abort, 1742's
/// loading, 1785's no-module, 1759's IO and 1780's general error. The pin has an
/// eighth here — the security text 1766 and 1773 send — and this module does not
/// carry it, because neither of the two catches that sends it can be reached from
/// a load whose bytes are already in memory. [docs/found/Q738.md](../../../../docs/found/Q738.md)
/// records that and the text.
const UPLOAD_ANOTHER_ALERT: &str = "Another Terrain Upload is in progress.  Please wait your turn!";
const UPLOAD_ABORTED_ALERT: &str = "Terrain Upload aborted by the client";
const UPLOAD_LOADING_ALERT: &str = "Terrain Upload Complete. Loading....";
const UPLOAD_NO_MODULE_ALERT: &str =
    "Unable to apply terrain.  Cannot get an instance of the terrain module";
const UPLOAD_IO_ALERT: &str =
    "There was an IO Exception loading your terrain.  Please check free space.";
const UPLOAD_GENERAL_ALERT: &str =
    "There was a general error loading your terrain.  Please fix the terrain file and try again";
/// The diagnostics route the decode hand-off reports on, beside the save
/// queue's `terrain-saves`.
const TERRAIN_DECODE_ROUTE: &str = "terrain-decodes";

/// `EstateManagementModule.TerrainUploader` (63): the one upload the region is
/// taking, with the two pieces of state the module reads that
/// [`XferUpload`] does not hold.
///
/// The pin's handler carries `remoteClient` and `LastActivity` beside the
/// machine's own fields (`EstateTerrainXferHandler.cs` 50-56), and Q736 left
/// both to this row because the machine "holds no clock and starts nothing"
/// (87) and the client is the region's to know. `Client` is an `LLClientView`
/// whose `IsActive` is [`ViewerLink::circuit_open`] here, and `LastActivity` is
/// the stamp `HandleUploadTerrain`'s idle check (1831-1836) compares against
/// `TerrainUploadIdle`, refreshed on every packet the upload took (96).
#[derive(Debug)]
pub(super) struct TerrainUploadPlace {
    /// The machine itself, `TerrainUploader`'s own type. `pub(super)` and not
    /// private because `frame/tests/terrain_upload.rs` witnesses that the place
    /// holds the id its ask carried and the figure the region's own size gives.
    pub(super) upload: XferUpload,
    /// `Client` (68): the viewer the place belongs to, and the one viewer
    /// every packet and alert this file answers is for.
    pub(super) client: Uuid,
    /// `LastActivity` (71): the frame's clock reading at the last packet the
    /// upload took, in milliseconds.
    last_activity_ms: i64,
}

impl Scene {
    /// `HandleUploadTerrain` (`EstateManagementModule.cs` 1826-1856): free a
    /// stale place, then either begin an upload or tell the viewer the region is
    /// busy. One post, no answer — the pin's handler returns nothing to its
    /// caller — and the packet's estate-command gate (`LLClientView.cs` 11236,
    /// the same one the download's arm runs) has already run on the region side.
    ///
    /// The stale check is the pin's, in the pin's order: `!Client.IsActive ||
    /// UtcNow - LastActivity > TerrainUploadIdle` (1831-1832), logged as 1834's
    /// warning and dropped as 1835's. It runs only when the next upload asks:
    /// the pin holds no timer, so a stale place keeps the region's one place
    /// until somebody asks for it, and so does this.
    pub(super) fn apply_upload_terrain(&mut self, agent: Uuid, client_filename: String) {
        let now = scene_now_ms();
        if self
            .terrain_upload
            .as_ref()
            .is_some_and(|place| self.upload_is_stale(place, now))
        {
            // 1834: `m_log.LogWarning("[TERRAIN]: Gave up the terrain upload
            // from {0} to {1}", Client.Name, Scene.Name)`. The frame has no
            // agent name and logs the id it has.
            let client = self
                .terrain_upload
                .as_ref()
                .map_or(Uuid::nil(), |place| place.client);
            tracing::warn!(
                "terrain-upload: gave up the terrain upload from {client} to {}",
                self.region_info.sim_name
            );
            // 1805-1813: the four unsubscribes and the clear.
            self.terrain_upload = None;
        }
        if self.terrain_upload.is_some() {
            // 1853: the region is busy. The pin's text carries two spaces after
            // the period.
            self.send(&agent, AvatarPacket::Alert(UPLOAD_ANOTHER_ALERT.to_owned()));
            return;
        }
        // 1844: `new EstateTerrainXferHandler(remote_client, clientFileName,
        // MaxTerrainFileSize())`. The name is the viewer's own, and the pin puts
        // all of it into the ask's `Filename` field with no cap (TB394);
        // Ferroan refuses a name past `xfer-upload.name-bytes` and begins
        // nothing, which is the refusal Q736's `begin` reports.
        let mut upload =
            match XferUpload::begin(&client_filename, max_terrain_file_size(&self.sim_geo.size)) {
                Ok(upload) => upload,
                // 1844-1849's order — construct, subscribe, then `RequestStartXfer`
                // — leaves a window in the pin where `mXferID` is still 0 and the
                // subscription is already live (Q736, docs/found/Q736.md, which
                // hands the closing of it to this row). Ferroan has no per-client
                // subscription: the route matches a packet's id against the one
                // place, and `begin`, the id and the ask all happen in this one
                // synchronous pass on the frame thread, so no packet can arrive
                // inside it. The window is closed by construction. The refusal needs
                // no alert either: the pin has no refusal here to match, and the
                // diagnostics inside `begin` are the readout.
                Err(BeginRefusal::NameTooLong) | Err(BeginRefusal::MaxTooLarge) => {
                    tracing::warn!(
                        "terrain-upload: the {}-byte name uploaded to {} was not begun",
                        client_filename.len(),
                        self.region_info.sim_name
                    );
                    return;
                }
            };
        // 1840-1842: the pin's debug line, before the ask.
        tracing::debug!(
            "terrain-upload: started receiving terrain upload for region {} from {agent}",
            self.region_info.sim_name
        );
        // 1849: `RequestStartXfer` (78-82) takes the region's next xfer id —
        // `Util.GetNextXferID` (691-700), whose counter Ferroan keeps per region
        // — and builds the packet `SendXferRequest` (6047-6057) writes. The
        // place is set before the ask goes out, so the id it carries is the id
        // the first packet is matched against.
        let xfer_id = self.terrain_xfer_ids.next_xfer_id();
        let ask = upload.request_start_xfer(xfer_id);
        self.terrain_upload = Some(TerrainUploadPlace {
            upload,
            client: agent,
            last_activity_ms: now,
        });
        self.send(&agent, AvatarPacket::RequestXfer(ask));
    }

    /// `HandleSendXferPacket` (`LLClientView.cs` 10354-10358) into `XferReceive`
    /// (`EstateTerrainXferHandler.cs` 87-151): one `SendXferPacket` datagram the
    /// viewer sent for an upload. `packet` is the number the viewer sent with
    /// its high bit still on, as 10357 passes it, and the machine's own
    /// `LastPacket` test (42, 130) reads it that way. `has_map` is the region's
    /// terrain channel's presence, which 1746 asks about.
    ///
    /// The pin routes this through the subscription it made at 1845, and that
    /// subscription is on the client that asked, so a packet any other viewer
    /// sends never fires the handler at all — whatever id it carries. Ferroan
    /// has one place and one frame thread, so `agent`, the client the circuit
    /// received the packet on, is compared against it here and a packet from
    /// anyone else is dropped with no answer, which is what the pin's absent
    /// subscription does. The id the packet does carry is matched inside the
    /// machine (89-90), and one that is not this upload's answers
    /// [`XferUploadReply::Foreign`] and does nothing either.
    pub(super) fn apply_xfer_upload_packet(
        &mut self,
        agent: Uuid,
        xfer_id: u64,
        packet: u32,
        data: &[u8],
        has_map: bool,
    ) {
        // The machine's answer and the place's viewer are read in a block of
        // their own: the reply is owned, so the borrow of the place ends here
        // and the sends below take `&self` again.
        let (reply, client) = {
            let Some(place) = self.terrain_upload.as_mut() else {
                // 1845's subscription is not live: no upload is being taken, so
                // the pin's `OnXferReceive` has no handler to fire.
                return;
            };
            // 1845 subscribes the handler on the client that asked, so another
            // viewer's packet reaches no handler and leaves the place alone.
            if agent != place.client {
                return;
            }
            let reply = place.upload.xfer_receive(xfer_id, packet, data);
            // 96, after the id test at 89-90: `LastActivity = DateTime.UtcNow`
            // on every packet the upload took, and on none it refused.
            if !matches!(reply, XferUploadReply::Foreign) {
                place.last_activity_ms = scene_now_ms();
            }
            (reply, place.client)
        };
        match reply {
            // 89-90: not this upload's id. No confirm, no append, nothing.
            XferUploadReply::Foreign => {}
            // 108-109: ahead of the one expected, so the viewer waits for the
            // confirm of the packet before it and nothing is sent.
            XferUploadReply::Awaited => {}
            // 101-105: taken already, or the upload is done. Confirmed again with
            // the number the viewer sent, high bit intact, and not appended.
            XferUploadReply::Reconfirmed { confirm } => {
                self.send(&client, AvatarPacket::XferConfirm(confirm));
            }
            // 115-123 with 144-145: the refusal. The hand-built abort goes out
            // first (144, `SendAbortXferPacket` 3040-3060), then
            // `TerrainUploadFailed` fires (145) and `HandleTerrainUploadFailure`
            // (1815-1824) frees the place, logs 1822's warning and alerts the
            // reason (1823).
            XferUploadReply::Refused { abort, reason } => {
                self.send(&client, AvatarPacket::XferAbort(abort));
                self.terrain_upload_failed(client, &reason.message());
            }
            // 125-134: the packet is taken and confirmed (129), and when the
            // number the viewer sent had the last-packet bit on (130-134) the
            // assembled file is what 147-150 and 153-156 raise
            // `TerrainUploadDone` with.
            XferUploadReply::Taken { confirm, file } => {
                self.send(&client, AvatarPacket::XferConfirm(confirm));
                if let Some(file) = file {
                    self.terrain_upload_complete(client, file, has_map);
                }
            }
        }
    }

    /// `AbortTerrainXferHandler` (`EstateManagementModule.cs` 1721-1731): the
    /// viewer ended a transfer. 1846 subscribes this handler on the client that
    /// asked, so `agent`, the client the packet arrived on, is compared with the
    /// place's viewer first and a packet from anyone else fires nothing at all,
    /// whatever id it carries — the pin's absent subscription on that client
    /// doing the work. The place then goes only when the id is the upload's
    /// (1725) — a packet for another transfer, or for one already finished,
    /// leaves it alone and the viewer is told nothing — and then the place is
    /// dropped (1727) and 1728 tells `remoteClient`, which 1846 makes the
    /// place's viewer and this sends to. `HandleAbortXfer` (`LLClientView.cs`
    /// 10366-10370) is the route, and the download machine's own abort runs
    /// beside it on the same post and answers any client's, because
    /// `XferModule.NewClient` 201-203 subscribes it on every client (Q735).
    pub(super) fn abort_terrain_upload(&mut self, agent: Uuid, xfer_id: u64) {
        let Some(place) = self.terrain_upload.as_ref() else {
            return;
        };
        // 1846 subscribes on the client that asked, so another viewer's abort
        // reaches no handler and leaves the place alone.
        if agent != place.client {
            return;
        }
        if !place.upload.ends_on_abort(xfer_id) {
            return;
        }
        let client = place.client;
        // 1805-1813: the four unsubscribes and the clear.
        self.terrain_upload = None;
        self.send(
            &client,
            AvatarPacket::Alert(UPLOAD_ABORTED_ALERT.to_owned()),
        );
    }

    /// `HandleTerrainApplication` (`EstateManagementModule.cs` 1733-1787) up to
    /// the load: free the place if it is still this viewer's (1737-1739), log
    /// 1741's debug line, send 1742's loading alert, and then — where the pin
    /// asks `Scene.RequestModuleInterface<ITerrainModule>()` (1744) and takes its
    /// `else` at 1783-1786 — find the region's terrain channel.
    ///
    /// The hand-off to the decode worker is 1750-1751's `terr.LoadFromStream`
    /// split in two: the load runs off this thread and the merge runs on it, when
    /// the channel comes back. A frame with no map has no terrain channel, which
    /// is 1746's null, and the file is not decoded at all — the pin's `else` sends
    /// the module alert and loads nothing either.
    fn terrain_upload_complete(&mut self, client: Uuid, file: UploadedFile, has_map: bool) {
        // 1737-1739: the place is this viewer's, so it goes before the load, as
        // the module doc records.
        if self
            .terrain_upload
            .as_ref()
            .is_some_and(|place| place.client == client)
        {
            self.terrain_upload = None;
        }
        // 1741: `m_log.LogDebug("[CLIENT]: Terrain upload from {0} to {1}
        // complete.", remoteClient.Name, Scene.Name)`.
        tracing::debug!(
            "terrain-upload: terrain upload from {client} to {} complete.",
            self.region_info.sim_name
        );
        // 1742: the alert before the load, in the pin's order.
        self.send(
            &client,
            AvatarPacket::Alert(UPLOAD_LOADING_ALERT.to_owned()),
        );
        // 1746 and 1783-1786: `terr != null`. The frame thread owns the only
        // terrain channel and hands it to a post as a borrow, so a post that
        // arrives without one is a region with no terrain, and the module alert
        // is the answer. The decode is not run for it.
        if !has_map {
            self.send(
                &client,
                AvatarPacket::Alert(UPLOAD_NO_MODULE_ALERT.to_owned()),
            );
            return;
        }
        // 1750-1751: `terr.LoadFromStream(filename, terrainStream)`. The worker runs
        // the load half and posts the channel back; [`Self::apply_terrain_decoded`]
        // merges it. The place is already free, so the answer is tied to no
        // place: a second upload may have begun and finished its own hand-off
        // by the time this one is answered, and the merge below is owed either
        // way because the bytes arrived.
        match self.terrain_decode_tx.try_send(crate::TerrainDecodeJob {
            agent: client,
            name: file.name,
            bytes: file.data,
        }) {
            Ok(()) => {}
            // The queue is one job deep and the region takes one upload at a
            // time, so this arm is a second completion inside one decode: the
            // bound refuses it and reports, as the save queue's full arm
            // refuses and keeps the flag. The file is dropped with it and the
            // ground is untouched.
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                refuse(
                    REGION_TERRAIN_DECODE_JOBS,
                    Kind::Hard,
                    TERRAIN_DECODE_JOBS as u64,
                    (TERRAIN_DECODE_JOBS + 1) as u64,
                    TERRAIN_DECODE_ROUTE,
                );
                tracing::error!(
                    "terrain-upload: the decode queue is full; the upload from {client} was \
                     dropped and the region's ground is unchanged"
                );
            }
            // A closed queue is no worker: the region stopped one, or none was
            // ever taken. As a save with no store worker is abandoned, the file
            // is abandoned with its own log line and the ground stays as it was.
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                tracing::error!(
                    "terrain-upload: the terrain decode queue is closed; the upload from \
                     {client} was dropped without a decode worker"
                );
            }
        }
    }

    /// `HandleTerrainApplication`'s answer arm: the decode worker's channel is
    /// back, so 1750-1751's load and the 1753-1754 alert run, or one of the
    /// pin's catches does.
    ///
    /// The merge is `TerrainModule.LoadFromStream`'s second half (462), at the
    /// thin overload's three zero arguments (440-443) — no displacement, no
    /// rotation and no rotation displacement, because the upload's own call is
    /// the two-argument form. `merge` writes through [`Heightmap::assign_cell`],
    /// so every changed cell taints its 16 m patch and the frame loop's two
    /// existing passes broadcast and store the ground.
    ///
    /// A refused decode leaves the map exactly as it was, and the region keeps
    /// running: the answer is a `Result`, the loader's own error is logged in
    /// place of the pin's `e.ToString()`, and the viewer is told which of the
    /// pin's alerts its body reached.
    pub(super) fn apply_terrain_decoded(
        &mut self,
        agent: Uuid,
        name: String,
        decoded: Result<Heightmap, TerrainError>,
        map: Option<&mut Heightmap>,
    ) {
        let Some(map) = map else {
            // No channel to merge into: the region lost it between the hand-off
            // and the answer, which the pin cannot express because its load is
            // synchronous. The viewer was already told it was loading (1742)
            // and there is no pin text for a channel that disappeared, so the
            // answer is logged and nothing is sent.
            tracing::error!(
                "terrain-upload: the terrain decoded for {agent} arrived with no terrain \
                 channel to merge into; the region's ground is unchanged"
            );
            return;
        };
        match decoded {
            Ok(loaded) => {
                // 1750-1751: `terr.LoadFromStream(filename, terrainStream)`,
                // the merge half. The pin holds `lock(m_scene)` across the load
                // and the merge (457-470); the exclusive borrow of `map` is the
                // same guarantee over the half that writes.
                crate::merge::merge(map, &loaded, [0.0; 3], 0.0, [0.0; 2]);
                // 463: `UpdateBakedMap()`, inside the same lock and after the
                // merge, so the estate-limit baseline and the `bakedterrain` row
                // follow the loaded ground. `apply_bake_terrain` is that body
                // (Q739); the pin reaches it only when the loader answered, and
                // so does this arm.
                self.apply_bake_terrain(Some(map));
                // 472: the loader's success line, which the pin logs before it
                // returns to the alert.
                tracing::info!("terrain-upload: file ({name}) loaded successfully");
                // 1753-1754: `new FileInfo(filename).Extension`, the text from
                // the last dot of the viewer's own name, joined into the alert.
                self.send(
                    &agent,
                    AvatarPacket::Alert(format!(
                        "Your terrain was loaded as a {} file. It may take a few moments to \
                         appear.",
                        loaded_extension(&name)
                    )),
                );
            }
            // 1756-1781: the pin's four catches. Which one a Ferroan loader
            // refusal reaches is decided by the exception the pin's own loader
            // throws for the same body, and [`TerrainError::is_io_exception`]
            // carries that mapping. Four refusals are an `IOException` and take
            // 1759: the image family's `SKBitmap.Decode` answering null
            // (`GenericSystemDrawing.cs` 106-107), which `TerrainModule`'s
            // `NotImplementedException`-only catch at 465-469 lets out of the
            // lock, and the three loaders' runs out of stream — LLRAW's
            // `ReadByte` (`LLRAW.cs` 164-176), RAW32's `ReadSingle`
            // (`RAW32.cs` 122-141) and a `.ter` body's `ReadInt16`/`ReadInt32`
            // (`Terragen.cs` 178-205) — which are all
            // `System.IO.EndOfStreamException`, whose base is
            // `System.IO.IOException`. Everything else reaches 1777's
            // `catch (Exception e)`: a `TerrainException` (468, 477) derives
            // from `Exception` alone (`TerrainException.cs` 30), and the
            // loaders' length, edge and taint-word refusals are at the pin an
            // undefined cast, an `OverflowException` or an
            // `IndexOutOfRangeException`, none of them an `IOException`.
            // `SecurityException` (1763-1769) and `UnauthorizedAccessException`
            // (1770-1776) sit between the two catches and both derive from
            // `SystemException`, so neither takes an `EndOfStreamException`;
            // they are .NET's own, from a file-system or code-access path this
            // load does not reach — the bytes are already in memory, `FileInfo`
            // is built and not read — and neither can fire, in the pin as much
            // as here. Their text, sent twice by the pin, is "There was a
            // security Exception loading your terrain.  Please check the
            // security on the simulator drive", and this module carries no
            // constant for it. docs/found/Q738.md records both unreachable
            // catches and this split.
            Err(error) if error.is_io_exception() => {
                // 1757-1758: "Error Saving a terrain file uploaded via the
                // estate tools." — the pin's own wording, which says Saving
                // where it means loading.
                tracing::error!(
                    "terrain-upload: error saving a terrain file uploaded via the estate tools. \
                     It gave us the following error: {error}"
                );
                self.send(&agent, AvatarPacket::Alert(UPLOAD_IO_ALERT.to_owned()));
            }
            Err(error) => {
                // 1777-1780: the general catch's line, which does say loading.
                tracing::error!(
                    "terrain-upload: error loading a terrain file uploaded via the estate tools. \
                     It gave us the following error: {error}"
                );
                self.send(&agent, AvatarPacket::Alert(UPLOAD_GENERAL_ALERT.to_owned()));
            }
        }
    }

    /// `HandleTerrainUploadFailure` (`EstateManagementModule.cs` 1815-1824):
    /// the machine refused the upload. The place goes when it is this viewer's
    /// (1819-1820), the warning at 1822 is logged whatever happened to the
    /// place, and the reason is the alert (1823) — the reason being the
    /// machine's own [`crate::xfer_upload::Refusal::message`], which is the text
    /// `TerrainUploadFailed` carries (145).
    fn terrain_upload_failed(&mut self, client: Uuid, reason: &str) {
        if self
            .terrain_upload
            .as_ref()
            .is_some_and(|place| place.client == client)
        {
            // 1805-1813.
            self.terrain_upload = None;
        }
        // 1822: `m_log.LogWarning("[TERRAIN]: Terrain upload from {0} to {1}
        // refused: {2}", remoteClient.Name, Scene.Name, reason)`.
        tracing::warn!(
            "terrain-upload: terrain upload from {client} to {} refused: {reason}",
            self.region_info.sim_name
        );
        self.send(&client, AvatarPacket::Alert(reason.to_owned()));
    }

    /// `HandleUploadTerrain`'s half of 1831-1832: the place's viewer has left,
    /// or nothing has arrived from it for [`TERRAIN_UPLOAD_IDLE_MS`].
    ///
    /// `!Client.IsActive` is both halves of the pin's one test in Ferroan: a
    /// viewer that has left is no longer in [`Scene::viewers`], and one whose
    /// circuit never opened was never active, which is
    /// [`ViewerLink::circuit_open`]'s own meaning.
    fn upload_is_stale(&self, place: &TerrainUploadPlace, now: i64) -> bool {
        let active = self.viewers.get(&place.client).is_some_and(|viewer| {
            viewer
                .link
                .circuit_open
                .load(std::sync::atomic::Ordering::Acquire)
        });
        !active || now - place.last_activity_ms > TERRAIN_UPLOAD_IDLE_MS
    }

    /// Tests only (Q738): age the held place by `millis`, which is what a
    /// viewer that stopped sending does to it. The pin reads
    /// `DateTime.UtcNow` against `LastActivity` (1832) and a test cannot wait
    /// out two minutes; this moves the place's own stamp and nothing else, and
    /// [`Self::upload_is_stale`] is the production predicate it feeds. The same
    /// shape as [`Scene::age_region_start`] (`scene_open.rs` 900) and
    /// [`TerrainFrame::xfer_clock_shift`] (`frame.rs` 6710): a bound measured
    /// against a wall clock is tested by moving the stamp, not by sleeping.
    #[cfg(test)]
    pub(super) fn age_terrain_upload(&mut self, millis: i64) {
        if let Some(place) = self.terrain_upload.as_mut() {
            place.last_activity_ms = place.last_activity_ms.wrapping_sub(millis);
        }
    }

    /// Tests only (Q738): the held place's own `LastActivity` stamp (71), in
    /// the frame's milliseconds. The two-minute bound is strict — the pin's
    /// `DateTime.UtcNow - LastActivity > TerrainUploadIdle` (1832) — and a test
    /// cannot read the stamp through [`Self::age_terrain_upload`], so the
    /// boundary is witnessed by feeding it to
    /// [`Self::terrain_upload_stale_at`] at an explicit `now`. `None` when no
    /// upload is held.
    #[cfg(test)]
    pub(super) fn terrain_upload_stamp(&self) -> Option<i64> {
        self.terrain_upload
            .as_ref()
            .map(|place| place.last_activity_ms)
    }

    /// Tests only (Q738): [`Self::upload_is_stale`], the production predicate,
    /// over the held place at an explicit `now`. `None` when no upload is held.
    #[cfg(test)]
    pub(super) fn terrain_upload_stale_at(&self, now: i64) -> Option<bool> {
        self.terrain_upload
            .as_ref()
            .map(|place| self.upload_is_stale(place, now))
    }
}

/// `MaxTerrainFileSize` (`EstateManagementModule.cs` 1799-1803):
/// `max(13 * RegionSizeX * RegionSizeY, 16L << 20) + 65536`.
///
/// The `16L << 20` term is the expression's floor and not its ceiling: `13`
/// bytes a point does not reach it until a square region is 1137 on a side. The
/// legal sizes below the crossing are the multiples of 256 up to 1024, since
/// `RegionInfo` makes a region a square that is a multiple of 256 (764-785) and
/// at most 4096 (799-805), so their figure is the floor plus the header,
/// 16,842,752; 1280 and above are legal too and take the `13 * points` term
/// instead, the largest the expression returns at `Constants.MaximumRegionSize`
/// (4096, `Constants.cs` 49) being `13 * 4096 * 4096 + 65536` = 218,169,344,
/// which is [`crate::xfer_upload::MAX_UPLOAD_BYTES`], so no legitimate region's
/// figure is refused by the machine's own ceiling.
///
/// The product is taken in `i64` and saturated, because a configured size is
/// outside input: `RegionInfo` clamps a region to 4096 a side (`RegionInfo.cs`
/// 799-805) and to a multiple of 256 (764-774), but a frame built by a test or
/// by a hand-written `[Startup]` geometry need not have gone through that clamp,
/// and a size that had not would otherwise wrap the product and hand the machine
/// a maximum below the file's own floor.
///
/// `pub(super)` for the same reason as [`TERRAIN_UPLOAD_IDLE_MS`]: the refusal
/// tests in `frame/tests/terrain_upload.rs` drive a file past the region's own
/// figure and must name the production expression's answer, not a copy of it.
pub(super) fn max_terrain_file_size(size: &(u32, u32)) -> i64 {
    let points = i64::from(size.0).saturating_mul(i64::from(size.1));
    let body = TERRAIN_BYTES_PER_POINT.saturating_mul(points);
    body.max(TERRAIN_MAX_FLOOR_BYTES)
        .saturating_add(TERRAIN_MAX_HEADER_BYTES)
}

/// `new FileInfo(filename).Extension` (`EstateManagementModule.cs` 1753): the
/// text from the last `.` of the name, dot included, and empty when the name
/// carries no dot or ends with one.
///
/// The rule is .NET's `Path.GetExtension`, measured against .NET 10 and recorded
/// by the oracle in `bot_persistence.rs` 355-386, whose table this repeats for
/// the names an upload can carry: `terrain.raw` is `.raw`, `noext` is empty,
/// `.hidden` is `.hidden` — a leading dot is an extension — and `trailing.` is
/// empty, because a dot in the last position is not one. The name is the
/// viewer's own text and never a path here, so there is no directory portion to
/// take a file name from, and the index is a `.`'s, which is a character
/// boundary in any UTF-8 name carrying one.
fn loaded_extension(name: &str) -> &str {
    let Some(dot) = name.rfind('.') else {
        return "";
    };
    if dot + 1 == name.len() {
        return "";
    }
    &name[dot..]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two ends of `MaxTerrainFileSize`, the floor it lands on for an
    /// ordinary region, and the sides the expression crosses on.
    #[test]
    fn the_size_figure_is_the_pins_expression_over_the_regions_own_size() {
        // `16L << 20` (1802), the expression's floor.
        let floor = 16_i64 << 20;
        let ceiling = floor + 65_536;
        // 1799-1803 at a 256-square region: `13 * 65536` = 851,968 is under the
        // floor, so the figure is the floor plus the header.
        assert_eq!(max_terrain_file_size(&(256, 256)), ceiling);
        // The largest region the pin admits: `13 * 4096 * 4096` is past the
        // floor, and the figure is the machine's own ceiling, so no legitimate
        // upload is refused by it.
        assert_eq!(
            max_terrain_file_size(&(4096, 4096)),
            crate::xfer_upload::MAX_UPLOAD_BYTES
        );
        assert_eq!(crate::xfer_upload::MAX_UPLOAD_BYTES, 218_169_344);
        // A rectangle takes its own product: `13 * 256 * 512` = 1,703,936 is
        // still under the floor.
        assert_eq!(max_terrain_file_size(&(256, 512)), ceiling);
        // The largest legal multiple of 256 under the crossing, which
        // `RegionInfo` (764-774) is what makes a region's size.
        assert_eq!(max_terrain_file_size(&(1024, 1024)), ceiling);
        // And the smallest legal one past it.
        assert_eq!(
            max_terrain_file_size(&(1280, 1280)),
            13 * 1280 * 1280 + 65_536
        );
        // The exact crossing, one side under and one over: `13 * 1136²` =
        // 16,776,448 still lands on the floor and `13 * 1137²` = 16,805,997 does
        // not, so 1136 is the last square side the floor covers.
        assert!(13 * 1136 * 1136 < floor);
        assert!(13 * 1137 * 1137 > floor);
        assert_eq!(max_terrain_file_size(&(1136, 1136)), ceiling);
        assert_eq!(
            max_terrain_file_size(&(1137, 1137)),
            13 * 1137 * 1137 + 65_536
        );
        // A size that did not go through `RegionInfo`'s clamp saturates instead
        // of wrapping, so the figure stays far above the ceiling rather than
        // becoming a negative maximum the machine would refuse.
        assert!(max_terrain_file_size(&(u32::MAX, u32::MAX)) > i64::from(u32::MAX));
    }

    /// `Path.GetExtension` over the names an upload carries, against the table
    /// `bot_persistence.rs` 355-386 records from .NET 10.
    #[test]
    fn the_loaded_extension_is_the_pins_path_get_extension() {
        assert_eq!(loaded_extension("terrain.raw"), ".raw");
        assert_eq!(loaded_extension("my terrain"), "");
        assert_eq!(loaded_extension(".hidden"), ".hidden");
        assert_eq!(loaded_extension("trailing."), "");
        assert_eq!(loaded_extension("a.b.ter"), ".ter");
        // A name that selects no loader row answers this extension and then the
        // pin's `TerrainException` (476-477), which is the general alert's case.
        assert_eq!(loaded_extension("terrain.xyz"), ".xyz");
        // And a name that does select one reports the loader's own key.
        assert_eq!(loaded_extension("terrain.r32"), ".r32");
    }

    /// The alert texts this module sends, byte-exact against the pin, and the
    /// one the pin sends that it does not: `EstateManagementModule.cs` 1728,
    /// 1742, 1759, 1780, 1785, 1853 and the two-space period 1766 and 1773
    /// share. A text that drifts here is a text a viewer reads differently, so
    /// each is written out and compared rather than described.
    #[test]
    fn the_alert_texts_are_the_pins_own() {
        assert_eq!(
            UPLOAD_ANOTHER_ALERT,
            "Another Terrain Upload is in progress.  Please wait your turn!"
        );
        assert_eq!(UPLOAD_ABORTED_ALERT, "Terrain Upload aborted by the client");
        assert_eq!(UPLOAD_LOADING_ALERT, "Terrain Upload Complete. Loading....");
        assert_eq!(
            UPLOAD_NO_MODULE_ALERT,
            "Unable to apply terrain.  Cannot get an instance of the terrain module"
        );
        assert_eq!(
            UPLOAD_IO_ALERT,
            "There was an IO Exception loading your terrain.  Please check free space."
        );
        assert_eq!(
            UPLOAD_GENERAL_ALERT,
            "There was a general error loading your terrain.  Please fix the terrain file and try again"
        );
        // The pin's eighth, sent by 1766 and 1773 and unreachable from a load
        // whose bytes are already in memory, so no constant above carries it.
        // The claim is about the set, so it is asserted against the set: six
        // texts, and the security text is not one of them.
        const PIN_SECURITY_ALERT: &str = "There was a security Exception loading your terrain.  Please check the security on the simulator drive";
        let sent = [
            UPLOAD_ANOTHER_ALERT,
            UPLOAD_ABORTED_ALERT,
            UPLOAD_LOADING_ALERT,
            UPLOAD_NO_MODULE_ALERT,
            UPLOAD_IO_ALERT,
            UPLOAD_GENERAL_ALERT,
        ];
        assert_eq!(sent.len(), 6);
        assert!(!sent.contains(&PIN_SECURITY_ALERT));
        // The idle window is the pin's two minutes (1793), in milliseconds.
        assert_eq!(TERRAIN_UPLOAD_IDLE_MS, 2 * 60 * 1000);
    }
}
