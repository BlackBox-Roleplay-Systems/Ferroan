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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q482e's landmark leg (P4.G9.8e): the scan, the door admission and the
//! answer's decode behind `llTeleportAgent`'s landmark branch.
//!
//! The pin's body is `LSLSystemAPI.cs` 4599-4635 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Of its five legs this module
//! carries three, and names the other two as another row's:
//!
//! * the inventory scan (4613-4617) — the task inventory walked by **name
//!   alone**, breaking at the first match whatever the item's type, and only
//!   then type-checked (4619). The order is the pin's code and **not** its
//!   suite: `TaskInventoryDictionary` is a `Dictionary<UUID, TaskInventoryItem>`
//!   overriding no enumerator, so two items may carry one name and which the
//!   scan reaches is .NET's and not contractual. A notecard named like a
//!   landmark shadowing it is therefore read off 4615-4619 and witnessed by
//!   this row's rig, and the pin's own
//!   `AMissingLandmarkOrAnItemThatIsNotALandmarkMovesNobodyAndShoutsAnError`
//!   witnesses the other half — a name the prim does not carry and a notecard's
//!   own name each move nobody, and the two misses share one shout sentence.
//! * the asset read, which is Q448's door and not a new one: one region task,
//!   one bounded queue, the answer posted back on a later frame (`D6`, `D39`).
//! * the decode and the destination — `AssetLandmark` over the fetched bytes
//!   (`crates/ferroan-scene/src/landmark_asset.rs`), then
//!   [`ServerTeleport::Landmark`], which the circuit resolves through the grid
//!   as `EntityTransferModule.RequestTeleportLandmark` does.
//!
//! The two legs this module does **not** carry are the gates and the throttle.
//! `llTeleportAgent` opens with `SlTeleportTarget` (4411-4448) at 4601, ahead of
//! the scan, and closes with `SlTeleportThrottleAllows` (4388, its three
//! constants at 4383) at 4633, after the miss and before the teleport, and both
//! belong to the binding row Q482b, which `WORK_QUEUE.md` gates on this one.
//! The land-privilege rule `IsTeleportAuthorized` (4340-4378) is **not** one of
//! them: this call never reaches it, and it is the two siblings that do —
//! `llTeleportAgentHome` (4452, at 4463) and `iwTeleportAgent` (4475, at 4482).
//! [`TerrainFrame::landmark_teleport`] is therefore the narrow internal call
//! that row binds, in the shape [`TerrainFrame::server_teleport`] is, and
//! nothing here binds an LSL function.
//!
//! The presence is **not** re-checked here on the way in: `Scene::server_teleport`'s
//! own membership rule is the pin's `GetScenePresence` leg, and it runs when the
//! answer arrives, which is what catches an avatar who left while the asset was
//! read. The pin re-checks it at that point twice more — `Scene.cs` 5461-5463
//! and `EntityTransferModule.cs` 1648-1650 — and answers a null or deleted
//! presence with a silent return: no packet and no shout.

use super::*;
use ferroan_diag::{Kind, REGION_LANDMARK_FETCH_JOBS, refuse};

use crate::inventory_edits::{
    LANDMARK_JOBS, LANDMARK_TEXT_BYTES, LandmarkAsk, LandmarkFetch, LandmarkJob,
};
use crate::landmark_asset::{ASSET_LANDMARK_TYPE_CODE, LandmarkDecode, decode_asset_landmark};
use crate::notecard::script_error_shout;
use crate::server_teleport::ServerTeleport;

impl Scene {
    /// The miss's sentence, verbatim: `ShoutError` at 4630 builds
    /// `"llTeleportAgent: Could not find landmark '" + landmark + "' in the
    /// object's inventory."`, and `ShoutError` (658-663) prefixes
    /// `"Script error: "` and caps it, which [`script_error_shout`] does.
    ///
    /// One sentence covers every miss the pin reaches here — no item by that
    /// name, an item of another type, an asset the service does not hold, an
    /// asset whose own type is not a landmark, a body past the frame's ceiling
    /// and a body the decode refuses — because the pin's own code does: all of
    /// them leave `lm` null and fall into the one `if (lm == null)` at 4628.
    fn landmark_miss_body(name: &str) -> String {
        format!("llTeleportAgent: Could not find landmark '{name}' in the object's inventory.")
    }

    /// The landmark leg's half of `llTeleportAgent` (4613-4634): find the named
    /// item in the asking script's prim, read its asset through the door, and
    /// move `agent` where the landmark names. The gates and the throttle are
    /// Q482b's; this is the body between them.
    ///
    /// A miss shouts on **this** frame and spends no queue slot, as the pin's
    /// does: the shout needs no asset, so a name the prim does not carry is
    /// answered before any read is admitted. A hit admits the job and answers
    /// nothing here; the shout or the teleport rides the answer, on a later
    /// frame.
    pub(super) fn landmark_teleport(
        &self,
        asker: Uuid,
        asker_part: u32,
        agent: Uuid,
        name: &str,
        look_at: [f32; 3],
    ) {
        // A part the region no longer holds. The pin has no branch for it — its
        // scan reads `m_host.TaskInventory` and a gone host throws inside the
        // script's own call — so this is Ferroan's own guard for the frame's
        // case, and it answers nothing, as every scene call does for a gone
        // part, with no presence to shout to either.
        let Some(part) = self.objects.view(asker_part).map(|view| view.part) else {
            log::warn!(
                "ferroan-scene: the landmark '{name}' was asked for by script {asker} of a part \
                 the region no longer holds; no teleport was requested"
            );
            return;
        };
        // The scan, by name alone and breaking at the first match (4613-4617):
        // `foreach (var kvp in m_host.TaskInventory) if (kvp.Value.Name ==
        // landmark) { lmItem = kvp.Value; break; }`. The type is **not** part of
        // it, and a part's items are held in stored order, so the first item of
        // any type carrying the name is the one the leg goes on to type-check.
        let found = part.items.iter().find(|item| item.name == name);
        let Some(item) = found else {
            self.landmark_miss(asker, name);
            return;
        };
        // The type check, after the scan (4619): `lmItem.Type ==
        // (int)AssetType.Landmark`. An item of that name and another type is
        // the pin's miss and not its hit, and it shadows a landmark of the same
        // name the scan never reached.
        if item.asset_type != crate::inventory_edits::ASSET_TYPE_LANDMARK {
            self.landmark_miss(asker, name);
            return;
        }
        let job = LandmarkJob {
            asset: item.asset_id,
            asker,
            asker_part,
            name: name.to_owned(),
            ask: LandmarkAsk::Teleport { agent, look_at },
        };
        match self.landmark_tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                refuse(
                    REGION_LANDMARK_FETCH_JOBS,
                    Kind::Hard,
                    LANDMARK_JOBS as u64,
                    (LANDMARK_JOBS as u64).saturating_add(1),
                    "landmark-fetch",
                );
                drop(job);
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // The region wired no landmark worker. That has no pin
                // counterpart — the pin's queue is the process thread pool,
                // which is always there — so the line names the fault and the
                // script is answered with the pin's null-asset miss: from its
                // side a dropped job and a null asset are the same observable,
                // and for this leg that observable is the shout. The dataserver
                // leg's `Closed` arm posts nothing, because its own null answer
                // is the empty text and Q448 chose the silence.
                log::error!(
                    "ferroan-scene: the landmark queue is closed; the fetch for '{name}' was dropped without a worker"
                );
                drop(job);
                self.landmark_miss(asker, name);
            }
        }
    }

    /// One miss: the shout and nothing else. `ShoutError` reaches
    /// `scene.SimChat` from the host prim on `DEBUG_CHANNEL` (662, 670-683),
    /// and Ferroan's answer for it is one say to the asking item — the shape
    /// Q375's fetch-failure shout already takes (`notecard_fetch_failed`). The
    /// loss is logged first, as that one is, so a miss with no thread to shout
    /// to is not silent.
    fn landmark_miss(&self, asker: Uuid, name: &str) {
        if let Some(thread) = self.script_clock.thread.as_ref()
            && let Err(error) =
                thread.post_shout(asker, script_error_shout(&Self::landmark_miss_body(name)))
        {
            log::warn!(
                "ferroan-scene: the landmark miss shout did not reach the script thread: {error}"
            );
        }
    }

    /// The teleport leg's answer, on the frame the worker posted it (Q482e).
    ///
    /// Every refusal here is the pin's miss and carries its one sentence
    /// (4628-4631): no asset, an asset of another type, a body past the frame's
    /// ceiling, and a body `AssetLandmark` refuses. The decode's two refusals
    /// are the pin's `FormatException` at 109-112, caught at 4625 and turned
    /// into the same null landmark. The leg that teleports answers the pin's
    /// `World.RequestTeleportLandmark`, which sends no shout of its own: the
    /// grid's miss is `SendTeleportFailed("Landmark region not found")`
    /// (1653-1657), a packet the circuit sends and not a line to the script.
    pub(super) fn landmark_teleport_answered(
        &self,
        job: &LandmarkJob,
        agent: Uuid,
        look_at: [f32; 3],
        fetch: LandmarkFetch,
    ) {
        let LandmarkFetch::Data { type_code, data } = &fetch else {
            // `World.AssetService.Get` answered null or the body was empty, and
            // the leg's own guard is `asset?.Data != null &&
            // asset.Data.Length > 0` (4622). The door answers both as `Missing`;
            // an outage is included, as the pin's is.
            self.landmark_miss(job.asker, &job.name);
            return;
        };
        // The asset's own type, checked after the read (4622): `asset.Type ==
        // (sbyte)AssetType.Landmark`, on the same line as the body guard. An
        // item of the right name and the wrong asset is the pin's miss, and the
        // dataserver leg never looks — its scan matched the item's type already
        // (5892) and it parses whatever comes back.
        if *type_code != ASSET_LANDMARK_TYPE_CODE {
            self.landmark_miss(job.asker, &job.name);
            return;
        }
        if data.len() > LANDMARK_TEXT_BYTES {
            // The frame thread's ceiling on the fetched text, reported under the
            // same bound the dataserver leg reports under
            // (`region.landmark-text-bytes`): the decode and the lossy copy
            // before it run here, on the thread that does no I/O (`D39`), and
            // the pin caps nothing. The body is already bounded at the transport
            // by `asset.remote-body`, so this bounds the work and not the memory.
            Self::refuse_landmark_text(data.len());
            self.landmark_miss(job.asker, &job.name);
            return;
        }
        let decoded = decode_asset_landmark(data);
        match &decoded {
            LandmarkDecode::Parsed(landmark) => {
                let spec = ServerTeleport::Landmark {
                    region_id: landmark.region_id,
                    region_handle: landmark.region_handle,
                    position: landmark.position,
                    look_at,
                };
                match self.server_teleport(agent, spec) {
                    Ok(()) => {}
                    // The avatar left while the asset was read, or the region
                    // installed no teleport sink, or its seat did not take the
                    // command. The pin answers all three silently —
                    // `GetScenePresence` at `Scene.cs` 5461-5463 returns on a
                    // null or deleted presence and `EntityTransferModule`'s own
                    // re-check (1648-1650) does the same — and no packet goes out
                    // on any of them, so the line is the only readout.
                    Err(refusal) => {
                        log::warn!(
                            "ferroan-scene: the landmark '{name}' (asset {asset}) named a \
                             destination for agent {agent} but the teleport was refused \
                             ({refusal:?}); no packet was sent",
                            name = job.name,
                            asset = job.asset
                        );
                    }
                }
            }
            // Both refusals are the pin's `FormatException`, caught at 4625 and
            // answered with the same miss. The decode names which one so the log
            // tells a landmark with no region from one with no position, and the
            // script hears one sentence either way.
            refused => {
                log::warn!(
                    "ferroan-scene: the landmark '{name}' (asset {asset}) was refused by the \
                     decode ({refused:?}); the script hears the miss",
                    name = job.name,
                    asset = job.asset
                );
                self.landmark_miss(job.asker, &job.name);
            }
        }
    }
}
