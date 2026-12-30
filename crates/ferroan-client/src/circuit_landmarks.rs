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
//     (HandleTeleportLandmarkRequest 10709-10755, HandleRegionHandleRequest
//       10822-10826 and SendRegionHandle 3828-3834)
//   Source/OpenSim.Region.CoreModules.Framework.ServiceThrottle/ServiceThrottleModule.cs
//     (OnNewClient 102-105 and OnRegionHandleRequest 107-134)
//   Source/OpenSim.Region.CoreModules.Framework.EntityTransfer/EntityTransferModule.cs
//     (OnNewClient 536-545, RequestTeleportLandmark 1638-1668 and
//       TeleportHome 1679-1757 — the two subscribers this door's events reach)
//   Source/OpenSim.Framework/AssetLandmark.cs (InternData 64-113, read through
//       ferroan-scene's `decode_asset_landmark` and not re-implemented here)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The two doors below keep the pin's branch order and its sentences. A zero
// `LandmarkID` is the home request and nothing else (10747-10752); a non-zero
// one reads the asset before it reads the region (10717 before 10754), answers
// the pin's two asset sentences at 10730 and 10743, and then runs the
// destination lookup and the reduction this circuit already owns from Q482e.
// `HandleRegionHandleRequest` raises its event and returns (10822-10826), and
// the tree's one subscriber sends the reply only for a live client, a row that
// answered and a handle that is not zero (`ServiceThrottleModule.cs` 112-128,
// the lookup at 125 and the send at 128) — every other answer is silence, and
// this module sends nothing for it either.
// What is Ferroan's own — the two reads leaving the circuit's loop, the two
// in-flight caps and the seat as the push-back — is in
// [`MAX_LANDMARK_ASSET_READS`], [`MAX_REGION_HANDLE_READS`] and
// [docs/limits/client.region-handle-reads.md](../../../docs/limits/client.region-handle-reads.md).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit's two viewer-opened grid reads (Q916): `TeleportLandmarkRequest`
//! (65) and `RegionHandleRequest` (309), neither of which reaches the frame.
//!
//! Both are grid reads the pin runs on the viewer's own packet thread —
//! `LLClientView.HandleTeleportLandmarkRequest` calls `m_assetService.Get` at
//! 10717 and then invokes the module's handler at 10754, and
//! `HandleRegionHandleRequest` raises `OnRegionHandleRequest` at 10825 — and
//! Ferroan's circuit loop must not block on HTTP (D6), so each read leaves the
//! loop on a spawned task and its answer comes back on the agent's
//! [`ServerTeleportSeat`](crate::server_teleport::ServerTeleportSeat) queue,
//! which the serve loop drains. That is the shape
//! [`crate::server_teleport::HomeSource`]'s three siblings already carry, and
//! the two doors join them here rather than in `circuit.rs` by the rule the
//! avatar-properties bridge states for Q758's and Q885's.
//!
//! The landmark door does not re-implement the landmark decode. The asset's
//! bytes go through `ferroan_scene::landmark_asset::decode_asset_landmark`, the
//! same `AssetLandmark.InternData` port Q482e's script route uses, and the
//! parsed landmark becomes the same [`TeleportLandmarkDestination`] that route's
//! `ServerTeleport::Landmark` spec carries — so the destination lookup, the
//! `Util.CompareRegionHandles` reduction and the two flag bits are Q482e's
//! already-tested path and this module only supplies its input. What the two
//! routes differ in is recorded on [`LandmarkAssetOutcome`] and in the two
//! sentences below, and the difference that matters is that **the pin's viewer
//! route never looks at the asset's type**, while `llTeleportAgent`'s landmark
//! leg does (`LSLSystemAPI.cs` 4622).

use super::*;

impl State {
    /// `HandleTeleportLandmarkRequest` (`LLClientView.cs` 10709-10755 at Pin10
    /// `7dbaf74dd6`), the viewer's landmark teleport and its home form in one
    /// packet.
    ///
    /// A zero `Info.LandmarkID` is the whole home request: the handler invokes
    /// `OnTeleportHomeRequest` (10750) and returns, and the tree's one
    /// subscriber is `EntityTransferModule.OnNewClient`'s
    /// `OnTeleportHomeRequest += TriggerTeleportHome` (538), which reaches
    /// `TeleportHome` (1679-1757). Ferroan's circuit already owns that path end
    /// to end as `ServerTeleport::Home` — its in-transit refusal at 1716, its
    /// three `SendTeleportFailed` sentences and the
    /// `SetLastToTarget | ViaHome` hop — so a zero identifier is that path and
    /// this module reads nothing of its own for it.
    ///
    /// A non-zero identifier reads the landmark asset first (10717) and only
    /// then reaches the module (10754), so the read leaves this loop and its
    /// answer comes back as
    /// [`ServerTeleportCommand::LandmarkAssetResolved`](crate::server_teleport::ServerTeleportCommand::LandmarkAssetResolved)
    /// for [`Self::teleport_landmark_asset_resolved`] to answer. The pin's
    /// second asset leg, `FindAssetInUserAssetServer` (10763-10774), reads the
    /// client's own `AssetServerURI` cap and is not ported: a landmark held on
    /// another grid's asset server is the foreign-asset-server part the Q916
    /// brief defers, and the source's null covers it as
    /// [`LandmarkAssetOutcome::Missing`].
    ///
    /// No presence check runs here and none should. The pin's handler reads the
    /// asset with no presence in hand — the presence checks are the module's at
    /// 1648-1650 and `Teleport`'s at 620-627, both after the read — and
    /// [`Self::teleport_landmark`] carries them on the way back, in the pin's
    /// order. A viewer who logged out while the asset was read therefore spends
    /// one read and gets no packet, which is what the pin does.
    pub(super) async fn teleport_landmark_request(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        landmark_id: Uuid,
    ) -> Result<(), CircuitError> {
        if landmark_id.is_nil() {
            return self.teleport_home(sock, to, expect).await;
        }
        let (Some(source), Some(tx)) = (
            self.landmark_asset_source.clone(),
            self.teleport_seat.as_ref().map(ServerTeleportSeat::sender),
        ) else {
            // The region installs the seat and the sources together; without
            // either the read has nowhere to answer. The pin's own answer for a
            // null asset is a sentence, but that is the *grid's* answer and not
            // the region's: a circuit the region has not armed has no seat to
            // push one onto either, so this drops the way the three sibling
            // reads drop and logs nothing the limit readouts do not already
            // carry.
            return Ok(());
        };
        // A command drained into a read has left the seat queue, so the queue's
        // bound does not bound the reads: the in-flight count is its own, the
        // `client.group-updates` shape and the three teleport siblings'. The
        // slot goes up before the spawn and the task frees it when the task ends
        // on any path. A request past the cap is dropped with a readout and no
        // packet, which is the shape a connector exception's dropped command
        // already has.
        let landmark_asset_reads = self.landmark_asset_reads.clone();
        let waiting = landmark_asset_reads.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_LANDMARK_ASSET_READS {
            landmark_asset_reads.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_SERVER_TELEPORT_ASSET_READS,
                Kind::Hard,
                MAX_LANDMARK_ASSET_READS as u64,
                waiting as u64 + 1,
                "server teleport",
            );
            return Ok(());
        }
        tokio::spawn(async move {
            // The slot frees when the task ends on any path: the answer sent,
            // the seat closed under it, or the serve that ended while the read
            // ran.
            struct Slot(Arc<AtomicUsize>);
            impl Drop for Slot {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _slot = Slot(landmark_asset_reads);
            let outcome = source.landmark_asset(landmark_id).await;
            match tx.try_send(ServerTeleportCommand::LandmarkAssetResolved(outcome)) {
                Ok(()) => {}
                // The queue is full of commands or answers the loop has not
                // drained: the limit, and the readout for it.
                Err(mpsc::error::TrySendError::Full(_)) => {
                    ferroan_diag::drop_bound(
                        ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                        Kind::Hard,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64 + 1,
                        "server teleport",
                    );
                }
                // The seat ended while the read ran: the serve is over, and with
                // it the agent's place here. Dropped silently, as the siblings'
                // push-back is.
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        });
        Ok(())
    }

    /// The landmark asset read's answer, on the serve loop.
    ///
    /// The pin's three asset answers, in its order: a null asset is
    /// `SendTeleportFailed("Could not find the landmark asset data")` (10730),
    /// a body `AssetLandmark` refuses is
    /// `SendTeleportFailed("Could not read the landmark asset data")` (10743),
    /// and a parsed landmark goes on to `OnTeleportLandmarkRequest` (10754),
    /// whose module reads the destination row and reduces
    /// (`EntityTransferModule.cs` 1643-1668) — all three of which this circuit
    /// already owns.
    ///
    /// There is no fourth answer at the pin. `m_assetService.Get` is
    /// `AssetServicesConnector.Get` (`AssetServicesConnector.cs` 127-140 at
    /// Pin10), which reaches the asset over
    /// `WebUtil.MakeGetRequest<AssetBase>` (1578) — and that method catches
    /// `HttpRequestException`, `InvalidOperationException` and `Exception`
    /// (1635-1659) and returns `deserial`, which 1586 initialised to `default`
    /// and nothing on those paths assigns (1666). So a transport failure, an
    /// error status and invalid XML all reach 10719 as the very same null an
    /// absent landmark does, and the viewer is told the missing-asset sentence
    /// either way. [`LandmarkAssetOutcome::Failed`] exists to keep the outage
    /// apart for the region's log, and this method sends the sentence the pin
    /// sends rather than staying silent.
    ///
    /// Neither sentence interpolates the asset, as the pin's do not (10730,
    /// 10743), so nothing on the wire names which landmark a viewer could not
    /// read; the pin names it only in the `LogWarning` beside each (10729,
    /// 10742). That warning is the region's, in `GridLandmarkAssetSource`, and
    /// is not restated here — this crate has no logger.
    pub(super) async fn teleport_landmark_asset_resolved(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        outcome: LandmarkAssetOutcome,
    ) -> Result<(), CircuitError> {
        match outcome {
            LandmarkAssetOutcome::Parsed(landmark) => {
                // `EntityTransferModule.cs` 1640 hands the module
                // `Vector3.Zero` as its `lookAt`, and the module passes that
                // unchanged to both of its `RequestTeleportLocation` calls
                // (1663, 1667). The landmark asset carries no look-at, so the
                // zero is the circuit's to add and it is the pin's own.
                let destination = TeleportLandmarkDestination {
                    region_id: landmark.region_id,
                    region_handle: landmark.region_handle,
                    position: landmark.position,
                    look_at: [0.0; 3],
                };
                self.teleport_landmark_viewer(destination).await
            }
            LandmarkAssetOutcome::Missing | LandmarkAssetOutcome::Failed => {
                // Both answers are the pin's one sentence, and they are one answer
                // there too: the pin's asset service returns null on a transport
                // failure and a null is the `lma is null` test at 10719, so an
                // outage reaches the viewer as the missing-asset sentence at 10730
                // exactly as an absent landmark does. `LandmarkAssetOutcome::Failed`
                // keeps the two apart for the region's log and not for the wire.
                self.send_teleport_failed(sock, to, expect, teleport::LANDMARK_NO_ASSET)
                    .await
            }
            LandmarkAssetOutcome::Unreadable | LandmarkAssetOutcome::Oversize => {
                // Both answers are the pin's one sentence: a body of another
                // format and a body past this circuit's ceiling are, from the
                // viewer's side, a landmark that could not be read. The two are
                // told apart in the limit's own readout, where the ceiling bites
                // (`region.landmark-asset-text-bytes`), and not here — this
                // crate has no logger, and the pin's own distinction lives in a
                // `LogWarning` beside the sentence at 10742.
                self.send_teleport_failed(sock, to, expect, teleport::LANDMARK_UNREADABLE)
                    .await
            }
        }
    }

    /// `HandleRegionHandleRequest` (`LLClientView.cs` 10822-10826 at Pin10
    /// `7dbaf74dd6`) and its one subscriber,
    /// `ServiceThrottleModule.OnRegionHandleRequest`
    /// (`ServiceThrottleModule.cs` 107-134): the handle of a region, asked for
    /// before the viewer shows or uses a landmark.
    ///
    /// The handler raises `OnRegionHandleRequest(c, rhrPack.RequestBlock.RegionID)`
    /// (10825) and returns; the module queues the row read on its processor job
    /// engine (133) and inside the job looks the region up (125) and sends
    /// `SendRegionHandle(regionID, r.RegionHandle)` (128) **only** when the
    /// client is still active, the scene is not shutting down, a row answered
    /// and its `RegionHandle` is not zero. Every other answer is silence — no
    /// packet, no log the pin does not already write — and so is this leg's.
    ///
    /// Two of the pin's four gates have no Ferroan counterpart and need none.
    /// `client.IsActive` (112, and again at 127) is this serve's own liveness:
    /// the command was drained by the loop that owns the socket, and an ended
    /// serve drops its seat, so a read that outlives it finds
    /// [`ServerTeleportCommand`]'s `Closed` arm and nothing is sent.
    /// `baseScene.ShuttingDown` (119) is the region's, and the frame stops
    /// seating new agents before it stops serving;
    /// a region going down answers a viewer's teleport with the same silence it
    /// answers this.
    ///
    /// The read leaves this loop for the reason the three teleport reads do,
    /// and unlike them the pin does not run it on the packet thread at all —
    /// `QueueJob` is the pin's own off-loop read — so this bound is the pin's
    /// shape and not an addition to it.
    ///
    /// No socket, peer or circuit expectation is taken, and the method is
    /// `&mut self` for the seat's sake alone: the read is not agent-specific —
    /// the pin passes `regionID` and nothing else to the job — and the reply
    /// carries no agent id either, so what the answer needs is the seat the
    /// question came in on and nothing else about the viewer who asked.
    pub(super) async fn region_handle_request(
        &mut self,
        region_id: Uuid,
    ) -> Result<(), CircuitError> {
        let (Some(source), Some(tx)) = (
            self.region_handle_source.clone(),
            self.teleport_seat.as_ref().map(ServerTeleportSeat::sender),
        ) else {
            // The seat and the source are installed together, and without
            // either the read has nowhere to answer. The pin's silence is its
            // own for a missing row; this is a region that never armed, which
            // has no row to answer from either.
            return Ok(());
        };
        let region_handle_reads = self.region_handle_reads.clone();
        let waiting = region_handle_reads.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_REGION_HANDLE_READS {
            region_handle_reads.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_REGION_HANDLE_READS,
                Kind::Hard,
                MAX_REGION_HANDLE_READS as u64,
                waiting as u64 + 1,
                "region handle",
            );
            return Ok(());
        }
        tokio::spawn(async move {
            struct Slot(Arc<AtomicUsize>);
            impl Drop for Slot {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _slot = Slot(region_handle_reads);
            // `UUID.Zero` as the scope, as the pin's `GetRegionByUUID(UUID.Zero,
            // regionID)` (125) passes: a zero scope is "any scope" in the grid
            // store, so a viewer may ask for the handle of a region on any grid
            // this region can reach — the same scope `GridLandmarkSource`
            // passes for the row the landmark's own destination needs, and the
            // reason neither read caches: the row moves.
            let outcome = source.region_handle(Uuid::nil(), region_id).await;
            match tx.try_send(ServerTeleportCommand::RegionHandleResolved { region_id, outcome }) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    ferroan_diag::drop_bound(
                        ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                        Kind::Hard,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64 + 1,
                        "server teleport",
                    );
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        });
        Ok(())
    }

    /// `LLClientView.SendRegionHandle` (3828-3834 at Pin10
    /// `7dbaf74dd6`): the reply, and the pin's one condition on sending it.
    ///
    /// `RegionIDAndHandleReply` carries the identifier the **request** named,
    /// not one read back off the row, because the row may answer null and the
    /// pin passes its own `regionID` parameter through at 128. A row that
    /// answered with a zero handle is not sent either — the pin tests
    /// `r.RegionHandle != 0` at 127 alongside the null — and neither is a
    /// failed read, so both answers are silence and only [`RegionHandleOutcome::Found`]
    /// produces a packet.
    ///
    /// The packet goes reliable on the **Land** category, which is the pin's
    /// own and not a choice: `OutPacket(reply, ThrottleOutPacketType.Land)`
    /// (3833) and `LLUDPClient.EnqueueOutgoing`'s
    /// `queue.Enqueue(packet, false)` (`LLUDPClient.cs` 520). Reliable because
    /// it answers a reliable request and the viewer waits on it before it shows
    /// a landmark, so a lossy send would hang the viewer's own landmark list
    /// rather than degrade it; queued because that is where the pin puts it, so
    /// it waits behind the bucket's ack gate and LAND budget like every other
    /// Land message instead of jumping this loop's queue.
    ///
    /// It therefore joins `pending_land` when the bucket has room and waits in
    /// [`Self::held_land`] when it does not (`udp.land-reply-hold`). A refusal
    /// would lose the reply for good — the acknowledgement that later frees the
    /// room frees it for nothing once the packet is gone — and the viewer's
    /// landmark list is waiting on it. [`Self::take_held_land`] puts it back on
    /// the bucket in the order the seat answered it.
    pub(super) fn teleport_region_handle_resolved(
        &mut self,
        region_id: Uuid,
        outcome: RegionHandleOutcome,
    ) -> Result<(), CircuitError> {
        let RegionHandleOutcome::Found(region_handle) = outcome else {
            // `NotFound` is the pin's missing row or its zero handle: the test at
            // `ServiceThrottleModule.cs` 127 fails and the `SendRegionHandle` at
            // 128 is never reached. `Failed` is Ferroan's transport error, which
            // the pin's connector answers null for, and a null row takes that
            // same test and the same silence.
            return Ok(());
        };
        let reply = teleport::region_handle_reply(region_id, region_handle);
        let payloads = encode_payload(&reply)?;
        if payloads.0.len() > self.land_room() {
            if self.held_land.len() >= MAX_HELD_LAND_REPLIES {
                ferroan_diag::drop_bound(
                    UDP_LAND_REPLY_HOLD,
                    Kind::Hard,
                    MAX_HELD_LAND_REPLIES as u64,
                    MAX_HELD_LAND_REPLIES as u64 + 1,
                    "udp",
                );
                return Ok(());
            }
            // One episode and not a report per reply the stall holds: the hold
            // was reported when it was taken, as `held_avatar` and `held_map`
            // report theirs.
            if self.held_land.is_empty() {
                ferroan_diag::hit(&ferroan_diag::Hit {
                    id: UDP_LAND_REPLY_HOLD,
                    kind: Kind::Soft,
                    configured: MAX_HELD_LAND_REPLIES as u64,
                    observed: 1,
                    action: ferroan_diag::Action::Delay,
                    route: "udp",
                    agent_id: None,
                });
            }
            self.held_land.push_back(payloads);
            return Ok(());
        }
        self.pending_land.extend(payloads);
        Ok(())
    }
}
