/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in the
 *       documentation and/or other materials provided with the distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

/*
 * Copyright (c) 2006-2016, openmetaverse.co
 * All rights reserved.
 *
 * - Redistribution and use in source and binary forms, with or without
 *   modification, are permitted provided that the following conditions are met:
 *
 * - Redistributions of source code must retain the above copyright notice, this
 *   list of conditions and the following disclaimer.
 * - Neither the name of the openmetaverse.co nor the names
 *   of its contributors may be used to endorse or promote products derived from
 *   this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
 * AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
 * LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
 * CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
 * GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
 * HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
 * LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT
 * OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleOSDMapHandler.cs
//     (Handle 88-133)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (the DispatchRegionInfo registration 231-232)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/DispatchRegionInfo.cs
//     (DispatchRegionInfo 13-43)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (EstateSetRegionInfoHandler 540-568, SetRegionInfobyCap 571-631)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.StructuredData/StructuredData.cs (the AsBoolean 95-129,
//     AsInteger 132-186 and AsReal 406-429 coercion tables, and the
//     OSDBoolean, OSDInteger, OSDLong, OSDReal, OSDString, OSDUUID, OSDDate,
//     OSDBinary and OSDArray overrides)
//   at OpenSim-NGC/libopenmetaverse
//    a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The coercion behavior itself is measured, not read: the pin links the
// NuGet UtopiaSkye.OpenMetaverse.StructuredData 1.2.9 (its
// Directory.Build.props), and that assembly's OSDString overrides differ
// from the source copy above. fixtures/region-write/cases/coerce.txt
// records every row the coercions answer, generated from the pin's own
// assemblies.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `DispatchRegionInfo` cap and the region's region-info write worker.
//!
//! `BunchOfCaps.EventManagerOnRegisterCaps` registers the cap as a POST
//! `SimpleOSDMapHandler` with `addToListener: true` and no authenticator
//! (`BunchOfCaps.cs` 231-232), so every accepted agent's seed carries its URL
//! and any method other than POST is the handler's 404. The handler
//! ([`SimpleOSDMapHandler.Handle` 88-133]) deserializes the body per the
//! pin's 15-byte header sniff, answers 400 to a body that does not parse or
//! is not a map, and runs [`DispatchRegionInfo.DispatchRegionInfo`
//! 13-43]: fewer than three keys is 400, an agent who is not present in the
//! scene or may not issue estate commands is 401, a region with no estate
//! module is 501, and the write itself is
//! [`EstateManagementModule.SetRegionInfobyCap` 571-631] — 200 when it
//! returns true, 501 when it does not. A coercion that throws escapes to the
//! handler's catch and answers 500 (122-130).
//!
//! [`SetRegionInfobyCap`] assigns one optional key per field of
//! `Scene.RegionInfo.RegionSettings`, in the source's order, with the
//! `agent_limit` clamp (598-601) and the `sim_access` bucket (610-617)
//! applied, then `Save()`, `TriggerRegionInfoChange()` and
//! `SendRegionInfoPacketToAll()` (628-631). The frame's
//! [`RegionInfoWrite`] is that assignment; [`crate::region_info_write::spawn_write_worker`]
//! runs the three tail steps in the pin's order on one worker task, and the
//! (260) `setregioninfo` write — [`EstateSetRegionInfoHandler` 540-568],
//! converted in `ferroan-client` — queues onto the same worker through
//! [`write_from_message`]. A write whose coercion threw moves the model and
//! stops: the pin's exception escapes before `Save()`, so the keys assigned
//! before it stay in memory, nothing is stored and nothing is sent
//! ([`WriteStage::ModelOnly`]).
//!
//! The (260) terrain methods share this queue and this worker (Q621).
//! [`EstateManagementModule.SetEstateTerrainBaseTexture` 635-683] and
//! [`SetEstateTerrainTextureHeights` 686-712] assign one corner of the same
//! `Scene.RegionInfo.RegionSettings` object and then run the same three tail
//! steps — `Save()`, `TriggerRegionInfoChange()` and
//! `sendRegionHandshakeToAll()` (681-683, 710-712) — so a region-info write
//! and a terrain write on two workers would read-modify-write one row and the
//! later save would carry the earlier one's fields back. One worker keeps the
//! two serialized, and the pin's own order within a packet: the `foreach` at
//! `LLClientView.cs` 11059 and 11077 fires one event per parameter block, so
//! one packet is several writes, each with its own save and handshake, and
//! [`TERRAIN_BLOCKS_PER_PACKET`] bounds how many one packet may carry onto
//! this worker. The (260) `estatechangecovenantid` method joins the same queue
//! and worker (Q724): [`HandleChangeEstateCovenantRequest` 787-796] assigns
//! the same object's `Covenant` and `CovenantChangedDateTime` and runs `Save()`
//! and `TriggerRegionInfoChange()` — no handshake — so a covenant write on a
//! second worker would read-modify-write the one row against the other three
//! paths. [`COVENANT_BLOCKS_PER_PACKET`] bounds how many ids one packet may
//! carry onto it. [`RegionWriteJob`] is what the queue carries; the module
//! keeps its name because the worker, the bound and the row are the
//! region-info write's.
//!
//! # Divergences
//!
//! [docs/found/Q616.md](../../../docs/found/Q616.md) records every departure
//! this module makes from the pin, with the reasoning: the JSON body the
//! pin's parser falls back to answers 400 here; the frame's absence answers
//! 501 before the presence check because there is no scene to look a
//! presence up in; an unbound gate fails closed to 501; the bounded write
//! queue (a Ferroan bound — the pin's cap path writes synchronously on the
//! HTTP thread) reports `region.info-writes` and answers 500; a store with
//! no row to modify skips the save; and the `Date` coercion models
//! `(int)(uint)TotalSeconds` through the measured .NET saturations.
//! [docs/found/Q621.md](../../../docs/found/Q621.md) adds the terrain tail's
//! three: `TriggerRegionInfoChange()` is left out of it because the event's
//! only subscriber is covenant-only and a terrain write does not change the
//! covenant; the fan-out rides the task outbox because the pin's
//! `ThrottleOutPacketType.Unknown` (`LLClientView.cs` 1049) is not a category
//! this circuit models; and a packet past [`TERRAIN_BLOCKS_PER_PACKET`] has
//! its tail cut and reports `region.terrain-blocks`, where the pin fires one
//! event per block with no bound beyond the wire.

#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, OnceLock};

use axum::http::StatusCode;
use ferroan_client::{
    CapAnswer, CapExchange, CapService, SetRegionInfoMessage, TerrainHeightsMessage,
    TerrainTextureMessage,
};
use ferroan_diag::{
    Action, Hit, Kind, REGION_COVENANT_BLOCKS, REGION_INFO_WRITES, REGION_TERRAIN_BLOCKS, hit,
    refuse,
};
use ferroan_llsd::{Llsd, Map, from_binary, from_notation, from_xml};
use ferroan_scene::{
    RegionInfoSettings, RegionInfoWrite, SettingsSource, TerrainApplied, TerrainFrame,
    TerrainSettings, TerrainWrite, WaterApplied, WaterWrite, open_region_settings,
    store_region_settings_on,
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::config::ObjectStore;
use crate::estate_connector::EstateConnector;
use crate::staff::StaffGate;

/// The cap name `BunchOfCaps.cs` 231 registers.
const CAP_NAME: &str = "DispatchRegionInfo";
/// `HttpResponse.DefaultContentType` (`OSHttpServer/HttpResponse.cs` 10).
/// `DispatchRegionInfo` sets no content type, so every answer carries it.
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";
/// Writes one region may hold in the queue before a write is refused, with
/// the `region.info-writes` readout (`docs/LIMITS.md`). The pin has no bound
/// here — its cap path writes synchronously on the HTTP thread and its (260)
/// path runs on the client's 5000-job packet queue (`LLClientView.cs` 555,
/// 8641; `JobEngine.cs` 182-216) — so this is Ferroan's own: one worker owns
/// the frame, the store and the fan-out, and a region that queues past this
/// is refusing writes rather than letting the frame answer drift.
pub const WRITE_QUEUE: usize = 16;

/// Converted blocks one (260) terrain packet may put on the queue, with the
/// `region.terrain-blocks` readout (`docs/LIMITS.md`).
///
/// [`WRITE_QUEUE`] bounds the *jobs* on this worker and one packet is one job,
/// so it says nothing about how much work one job carries. The pin's `foreach`
/// fires one event per parameter block (`LLClientView.cs` 11059, 11077) and
/// each handler runs `Save()`, `TriggerRegionInfoChange()` and
/// `sendRegionHandshakeToAll()` (`EstateManagementModule.cs` 681-683,
/// 710-712), so one packet is N writes, N saves and N fan-outs here too, and
/// the pin's only bound on N is the wire: `udp.datagram` (4096 bytes) leaves
/// about 800 converting `textureheights` blocks and about 110 `texturedetail`
/// ones ([docs/found/Q621.md](../../../docs/found/Q621.md)'s block-count
/// bullet). Each of Ferroan's blocks costs this worker one settings read and
/// one settings write ([`save_terrain_row`]) plus one fan-out to every open
/// viewer, where the pin's `Save()` writes from memory, so the unbounded
/// packet is the worse of the two and it queues ahead of the region-info
/// writes behind it.
///
/// Both handlers address four corners, 0 to 3, and refuse the rest at their
/// `default: return;` (`EstateManagementModule.cs` 656-657, 676-677,
/// 706-707), so a packet a viewer's terrain tool sends carries one block per
/// corner. This bound is sixteen times that and below both wire worst cases,
/// so it never reaches a packet a viewer sends and one a hostile estate owner
/// can send costs a twelfth of what the wire allows. It is Ferroan's own, as
/// [`WRITE_QUEUE`] is: the pin has no bound here.
pub const TERRAIN_BLOCKS_PER_PACKET: usize = 64;

/// Cut one packet's converted blocks to [`TERRAIN_BLOCKS_PER_PACKET`], keeping
/// the packet's order, and report the cut under `region.terrain-blocks`.
///
/// The cut runs before the job is queued, so the worker never sees a packet
/// past the bound and every block a job carries is one it writes, saves and
/// resends. A packet the bound does not reach is returned untouched and
/// reports nothing. The readout's observed value is the count the packet
/// carried rather than the bound, because that is the number the wire put
/// here, and the action is [`Action::Truncate`]: the packet's prefix survives
/// and its tail is cut, which is the pin's own prefix semantics at the throw
/// (`docs/found/Q621.md`'s one-packet-is-several-writes bullet) applied to a
/// packet the bound refuses to carry whole.
pub fn cut_terrain_writes(writes: Vec<TerrainWrite>) -> Vec<TerrainWrite> {
    if writes.len() <= TERRAIN_BLOCKS_PER_PACKET {
        return writes;
    }
    hit(&Hit {
        id: REGION_TERRAIN_BLOCKS,
        kind: Kind::Hard,
        configured: TERRAIN_BLOCKS_PER_PACKET as u64,
        observed: u64::try_from(writes.len()).unwrap_or(u64::MAX),
        action: Action::Truncate,
        route: "terrain",
        agent_id: None,
    });
    writes.into_iter().take(TERRAIN_BLOCKS_PER_PACKET).collect()
}

/// Converted ids one (260) `estatechangecovenantid` packet may put on the
/// queue, with the `region.covenant-blocks` readout (`docs/LIMITS.md`, D257).
///
/// [`WRITE_QUEUE`] bounds the *jobs* on this worker and one packet is one
/// job, so it says nothing about how much work one job carries. The pin's
/// `foreach` fires one event per parameter block (`LLClientView.cs`
/// 11140-11144) and each handler stores the row (`EstateManagementModule.cs`
/// 793-795), so one packet is N writes and N saves here too, and the pin's
/// only bound on N is the wire: `udp.datagram` (4096 bytes) leaves about 100
/// converting hyphenated-id blocks ([docs/found/Q724.md]'s block-count
/// bullet). Each of Ferroan's ids costs this worker one settings-row
/// read-modify-write, where the pin's `Save()` writes from memory, so the
/// unbounded packet queues ahead of the region-info and terrain writes behind
/// it.
///
/// A viewer's covenant dialog sends one block; this bound is sixty-four times
/// that and below the wire's worst case of about a hundred, so it never
/// reaches a packet a viewer sends, and a packet past it costs the worker the
/// bound's sixty-four writes and saves whatever the wire carried — the cut's
/// readout reporting the wire's own count. It is Ferroan's own, as
/// [`WRITE_QUEUE`] and [`TERRAIN_BLOCKS_PER_PACKET`] are: the pin has no
/// bound here.
pub const COVENANT_BLOCKS_PER_PACKET: usize = 64;

/// Cut one packet's converted ids to [`COVENANT_BLOCKS_PER_PACKET`], keeping
/// the packet's order, and report the cut under `region.covenant-blocks`.
///
/// The cut runs before the job is queued, so the worker never sees a packet
/// past the bound and every id a job carries is one it writes and saves. A
/// packet the bound does not reach is returned untouched and reports nothing.
/// The readout's observed value is the count the packet carried rather than
/// the bound, and the action is [`Action::Truncate`]: the packet's prefix
/// survives and its tail is cut, the pin's own prefix semantics at the throw
/// (`docs/found/Q621.md`'s one-packet-is-several-writes bullet) applied to a
/// packet the bound refuses to carry whole.
pub fn cut_covenant_ids(ids: Vec<Uuid>) -> Vec<Uuid> {
    if ids.len() <= COVENANT_BLOCKS_PER_PACKET {
        return ids;
    }
    hit(&Hit {
        id: REGION_COVENANT_BLOCKS,
        kind: Kind::Hard,
        configured: COVENANT_BLOCKS_PER_PACKET as u64,
        observed: u64::try_from(ids.len()).unwrap_or(u64::MAX),
        action: Action::Truncate,
        route: "covenant",
        agent_id: None,
    });
    ids.into_iter().take(COVENANT_BLOCKS_PER_PACKET).collect()
}

/// One queued write.
pub struct RegionInfoWriteJob {
    /// The fields to move, already clamped and bucketed.
    pub write: RegionInfoWrite,
    /// What runs after the frame's model move.
    pub stage: WriteStage,
    /// The cap's answer channel. `None` for the (260) path, which has no
    /// HTTP answer and no retry: the pin's packet queue drops a failed job
    /// with a log line (`JobEngine.cs` 246-250) and the connection lives.
    pub reply: Option<oneshot::Sender<Result<(), String>>>,
}

/// One job on the region's write queue (Q621): the region-info write Q616
/// added, one (260) terrain packet, one (260) `setregionterrain` packet
/// (Q622), one (260) `estatechangecovenantid` packet (Q724), one (260)
/// `telehub` packet (Q743), one estate console setter (Q727), or one
/// script-driven settings save (Q803). All seven paths mutate the same
/// `Scene.RegionInfo.RegionSettings` object and persist it, so one worker
/// serves all seven and they cannot interleave a read-modify-write.
pub enum RegionWriteJob {
    /// `setregioninfo` (260) or `DispatchRegionInfo`.
    Info(RegionInfoWriteJob),
    /// One `texturedetail` or `textureheights` packet (260).
    Terrain(TerrainWriteJob),
    /// One `setregionterrain` packet (260, Q622): the three arguments
    /// `SetRegionTerrainSettings` (`EstateManagementModule.cs` 720-723) writes,
    /// already converted at the circuit. One packet is one event, so one job is
    /// one write and one fan-out — unlike the two terrain methods, whose
    /// `foreach` fires one event per block.
    Water(WaterWrite),
    /// One `estatechangecovenantid` packet (260, Q724).
    Covenant(CovenantWriteJob),
    /// One `telehub` packet (260, Q743): the command word
    /// `HandleOnEstateManageTelehub` (`EstateManagementModule.cs` 1577-1612)
    /// switches on, the `param1` it reads at 11276-11282, and the viewer to
    /// answer at 1614-1615. One of the six viewer-driven paths — the other five
    /// being `Info`, `Terrain`, `Water`, `Covenant` and `Console` — and the one
    /// whose job writes two named columns of `RegionSettings`,
    /// `TelehubObject` and `l_SpawnPoints` (`RegionSettings.cs` 481-484,
    /// 486-517), and the only one of the seven whose frame leg answers whether a
    /// `Save()` ran at all (`ferroan_scene::telehub::TelehubOutcome::saved`).
    Telehub(ferroan_scene::telehub::TelehubInput),
    /// One estate console setter (Q727): `EstateManagementCommands.cs`
    /// `consoleSetTerrainTexture` (89-127), `consoleSetTerrainPBR` (128-165),
    /// `consoleSetWaterHeight` (166-188) or `consoleSetTerrainHeights`
    /// (189-243), past its argument parses and its region-coordinate filter.
    /// One command is one assignment and one tail, and the tail runs whatever
    /// the corner switch assigned — the console switches have no `default:`
    /// case, so a corner they carry none for still saves and still resends the
    /// handshake (122-124, 160-162, 183-185, 238-240).
    Console(ferroan_scene::ConsoleWrite),
    /// One script-driven `RegionSettings.Save()` the frame thread admitted
    /// (Q803). The seventh path to the one `RegionSettings` object: unlike the
    /// six above it starts from a *script* and not from a viewer, so the pin's
    /// inline `OnSave?.Invoke(this)` (`RegionSettings.cs` 120-123) runs here
    /// instead, and the frame thread never waits on the row. The job carries
    /// the value the caller put on the door and the caller's answer, and the
    /// leg assigns the one onto the row it opens — the same read-modify-write
    /// [`save_settings_row`] runs for the six, and with the same two refusals.
    ///
    /// The value is the caller's and not the scene's model, and that is the
    /// pin's own division: `osSetRegionSunSettings` (`LSLSystemAPI.cs`
    /// 13539-13551) assigns `rs.UseEstateSun` at 13546 and calls `rs.Save()` at
    /// 13549, so `Save()` persists whatever the model holds and the assignment
    /// belongs to the caller a few lines above it. Q520's row owns that
    /// function; this row owns neither the assignment nor a door that reads the
    /// model instead. The model's `use_estate_sun` is filled by the load
    /// (`RegionInfoSettings::from_stored`, `region_info.rs` 321) and read by
    /// nothing in production,
    /// because the estate-menu packet sends the literal `false`
    /// (`region_info.rs` 868, `EstateManagementModule.cs` 1911) and no write
    /// path copies the field onto a row — `apply_row`'s twelve are not among
    /// them — so the two cannot disagree on the wire. [docs/found/Q803.md]
    /// records the measurement and what Q520 owes when it starts assigning the
    /// field.
    ///
    /// No fan-out and no trigger that reaches a subscriber. The pin's sun call
    /// does raise one thing after the save: `TriggerEstateToolsSunUpdate`, on
    /// `World.EventManager`, at 13550. That event is declared at
    /// `EventManager.cs` 786-787 and raised from four call sites in the pin's
    /// tree — `OSSL_Api.cs` 1516 and 1540, `LSLSystemAPI.cs` 13550 and 21541 —
    /// and subscribed nowhere in it, so the invoke walks an empty invocation
    /// list. The estate packet's sun fields are the literals
    /// `EstateManagementModule.cs` 1908 (`sunHour = 0`) and 1911
    /// (`useEstateSun = false`) put in the args whatever the settings hold, and
    /// `TriggerRegionInfoChange()`'s only subscriber is the covenant check
    /// [docs/found/Q616.md] records as inert. The write has no wire observable,
    /// which is Q520's row's own finding.
    SettingsSave(ferroan_scene::SettingsSaveJob),
}

/// One (260) `estatechangecovenantid` packet (Q724): the converted covenant
/// ids, in the packet's order, and the one Unix-seconds stamp the pin's
/// `foreach` would have read. The pin fires one event per block and each
/// handler stamps `Util.UnixTimeSinceEpoch()` itself (`LLClientView.cs`
/// 11140-11144, `EstateManagementModule.cs` 794), so the walk's stamps all
/// fall inside the one instant the packet was processed; Ferroan takes that
/// instant once, when the region's gate handler runs, and every block of the
/// packet carries it (docs/found/Q724.md).
pub struct CovenantWriteJob {
    /// The ids the packet's walk converted, cut to
    /// [`COVENANT_BLOCKS_PER_PACKET`] before the job was queued.
    pub ids: Vec<Uuid>,
    /// The stamp, Unix seconds, for every block of this packet.
    pub at: i32,
}

/// One (260) terrain packet: the writes of its parameter blocks, in the
/// packet's order (Q621). Each block is one event in the pin's `foreach`
/// (`LLClientView.cs` 11059-11070, 11077-11089), so one packet is several
/// writes, several saves and several handshakes.
pub struct TerrainWriteJob {
    /// The converted blocks, each already carrying the requesting viewer's
    /// terrain-PBR flag where the pin reads one (640).
    pub writes: Vec<TerrainWrite>,
}

/// What a job runs after the model move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStage {
    /// The pin's full tail: `Save()`, the trigger and the fan-out
    /// (`EstateManagementModule.cs` 628-631).
    Full,
    /// The throw path: the exception escaped `SetRegionInfobyCap` before
    /// `Save()` (597, 609), so the model keeps the keys assigned before it
    /// and nothing else runs.
    ModelOnly,
}

/// Start the region's write worker. One task owns the queue: it moves the
/// model on the frame thread, stores the row and fans the packet out to
/// every client, in the pin's order. The handle ends when the queue closes,
/// which is shutdown: jobs left in it never run and their callers see the
/// dropped answer.
///
/// The connector (Q725) rides the covenant leg only: [`write_covenant_job`]
/// posts through it after each id's save, as the pin's
/// `TriggerRegionInfoChange()` does at `EstateManagementModule.cs` 796.
pub fn spawn_write_worker(
    frame: Arc<TerrainFrame>,
    inbox: mpsc::Receiver<RegionWriteJob>,
    store: Option<ObjectStore>,
    region: Uuid,
    connector: Option<Arc<EstateConnector>>,
) -> tokio::task::JoinHandle<()> {
    // A channel whose sender is held for the task's life never yields, so the
    // settings leg of [`run_worker`] waits forever and the worker is exactly
    // the one Q616 started: one queue, no script-driven save.
    let (hold, settings) = mpsc::channel(1);
    tokio::spawn(async move {
        let _hold = hold;
        run_worker(frame, inbox, settings, store, region, connector).await
    })
}

/// [`spawn_write_worker`] with the frame's script-driven save queue as a second
/// leg of the same task (Q803).
///
/// Both queues are drained by **one** worker, because the row's
/// read-modify-write is what the single worker exists to serialise: a sixth
/// path on a second task could store over a viewer write's read. The worker
/// takes whichever job is ready first, so a save admitted between two viewer
/// writes runs between them and never inside one; each queue keeps its own
/// order, which is what "two saves in a row keep their order" needs, since both
/// of them arrive on the frame's one queue.
///
/// The frame's sender for `settings` lives on `Scene`, so the queue closes when
/// the frame thread's scene does. That is not the worker's stop — the write
/// queue may still hold jobs — so [`run_worker`] swaps the closed receiver for
/// one that never yields and goes on serving the write queue.
pub fn spawn_write_worker_with_settings(
    frame: Arc<TerrainFrame>,
    inbox: mpsc::Receiver<RegionWriteJob>,
    settings: mpsc::Receiver<ferroan_scene::SettingsSaveJob>,
    store: Option<ObjectStore>,
    region: Uuid,
    connector: Option<Arc<EstateConnector>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run_worker(frame, inbox, settings, store, region, connector).await })
}

/// The worker's loop over both queues.
async fn run_worker(
    frame: Arc<TerrainFrame>,
    mut inbox: mpsc::Receiver<RegionWriteJob>,
    mut settings: mpsc::Receiver<ferroan_scene::SettingsSaveJob>,
    store: Option<ObjectStore>,
    region: Uuid,
    connector: Option<Arc<EstateConnector>>,
) {
    // The replacement leg's sender, held so the fresh channel never closes.
    // Nothing here holds the frame's own, which lives on `Scene`.
    let mut _settings_hold: Option<mpsc::Sender<ferroan_scene::SettingsSaveJob>> = None;
    loop {
        let mut closed = false;
        tokio::select! {
            job = inbox.recv() => {
                let Some(job) = job else { return };
                run_job(&frame, job, store.as_ref(), region, connector.as_ref()).await;
            }
            job = settings.recv() => {
                match job {
                    Some(job) => {
                        run_job(
                            &frame,
                            RegionWriteJob::SettingsSave(job),
                            store.as_ref(),
                            region,
                            connector.as_ref(),
                        )
                        .await
                    }
                    None => closed = true,
                }
            }
        }
        if closed {
            let (hold, fresh) = mpsc::channel(1);
            settings = fresh;
            _settings_hold = Some(hold);
        }
    }
}

/// One job end to end, with the outcome logged once here so both callers —
/// the cap's reply and the (260) path's silence — see the same line.
async fn run_job(
    frame: &TerrainFrame,
    job: RegionWriteJob,
    store: Option<&ObjectStore>,
    region: Uuid,
    connector: Option<&Arc<EstateConnector>>,
) {
    match job {
        RegionWriteJob::Info(job) => {
            let RegionInfoWriteJob {
                write,
                stage,
                reply,
            } = job;
            let outcome = write_job(frame, &write, stage, store, region).await;
            if let Err(error) = &outcome {
                tracing::warn!("ferroan-region: the region info write failed: {error}");
            }
            if let Some(reply) = reply {
                let _ = reply.send(outcome);
            }
        }
        RegionWriteJob::Terrain(job) => {
            // The (260) terrain path has no answer: the pin's packet queue
            // drops a failed job with a log line (`JobEngine.cs` 246-250) and
            // the connection lives, which is the same silence
            // [`RegionInfoWriteJob::reply`] documents for `setregioninfo`.
            if let Err(error) = write_terrain_job(frame, &job, store, region).await {
                tracing::warn!("ferroan-region: the terrain write failed: {error}");
            }
        }
        RegionWriteJob::Covenant(job) => {
            // The (260) covenant path has no answer either, for the same
            // reason (Q724).
            if let Err(error) = write_covenant_job(frame, &job, store, region, connector).await {
                tracing::warn!("ferroan-region: the covenant write failed: {error}");
            }
        }
        RegionWriteJob::Telehub(input) => {
            // The (260) telehub path answers nothing for the same reason
            // (Q743): the pin raises a void delegate the packet queue does not
            // wait on. Its frame leg is the only one of the seven that can
            // answer that it stored nothing, and [`write_telehub_job`] logs
            // that refusal here rather than answering it.
            if let Err(error) = write_telehub_job(frame, &input, store, region).await {
                tracing::warn!("ferroan-region: the telehub write failed: {error}");
            }
        }
        RegionWriteJob::Water(write) => {
            // The same silence as the terrain path: `setregionterrain` (260)
            // has no answer channel, and the pin's packet queue drops a failed
            // job with a log line (`JobEngine.cs` 246-250).
            if let Err(error) = write_water_job(frame, write, store, region).await {
                tracing::warn!("ferroan-region: the water write failed: {error}");
            }
        }
        RegionWriteJob::Console(write) => {
            // The same silence again, and for a stronger reason than the three
            // packet paths: the pin's console handler prints nothing at all
            // (122-124, 160-162, 183-185, 238-240 are assignments and a
            // fan-out, with no `Output` call), so there is no line a refusal
            // could join.
            if let Err(error) = write_console_job(frame, write, store, region).await {
                tracing::warn!("ferroan-region: the estate console write failed: {error}");
            }
        }
        RegionWriteJob::SettingsSave(job) => {
            // The one path of the seven that answers its caller, and not through
            // a log line alone: a script-driven `Save()` has no HTTP answer and
            // no packet queue to drop into, so the outcome rides the job's own
            // `done` channel and the warning joins it for the readout. The pin
            // prints nothing here either — `Save()` is an event invoke — so
            // the line is Ferroan's, as `run_job`'s own comment states.
            //
            // Two of the paths answer nothing (Q219b): an OAR load's telehub
            // save is admitted from the frame's tick with `done` `None`, as the
            // pin's `Save()` at `ArchiveReadRequest.cs` 775 is, so its outcome
            // reaches the operator through the warning and the
            // `region.settings-saves` readout alone.
            let ferroan_scene::SettingsSaveJob { what, done } = job;
            let outcome = write_settings_save_job(store, region, what).await;
            if let Err(error) = &outcome {
                tracing::warn!("ferroan-region: the settings save failed: {error}");
            }
            if let Some(done) = done {
                let _ = done.send(outcome);
            }
        }
    }
}

/// One admitted `RegionSettings.Save()` end to end: the row the store holds,
/// the column the caller named assigned onto it, and the write. The same
/// read-modify-write and the same two refusals as the six viewer-driven paths
/// — no store configured is the pin's `OnSave?.Invoke` with no subscriber, and
/// a store with no row for this region has nothing to modify — so a skipped
/// save answers `Ok` and is logged by [`save_settings_row`] rather than
/// refused.
///
/// Two columns ride this leg: the script-driven `UseEstateSun` (Q803) and an
/// OAR load's `TelehubObject` (Q219b, `ArchiveReadRequest.cs` 774-775). The
/// enum is what keeps them on one worker and one read-modify-write of one row.
///
/// No fan-out and no trigger that reaches a subscriber, for the reason
/// [`RegionWriteJob::SettingsSave`] gives.
async fn write_settings_save_job(
    store: Option<&ObjectStore>,
    region: Uuid,
    what: ferroan_scene::SettingsSave,
) -> Result<(), String> {
    match what {
        ferroan_scene::SettingsSave::Sun(use_estate_sun) => {
            save_settings_row(store, region, "sun settings", move |row| {
                row.use_estate_sun = use_estate_sun;
            })
            .await
        }
        ferroan_scene::SettingsSave::Telehub(telehub) => {
            save_settings_row(store, region, "telehub", move |row| {
                row.telehub_object = telehub;
            })
            .await
        }
    }
}

/// One estate console setter end to end (Q727): the model write on the frame
/// thread, then the handler's own tail in the handler's own order —
/// `RegionSettings.Save()` (122, 160, 183, 238) and
/// `sendRegionHandshakeToAll()` (124, 162, 185, 240).
///
/// `TriggerRegionInfoChange()` (123, 161, 184, 239) is not here: it fires
/// `OnRegionInfoChange`, whose only subscriber is the covenant check
/// [docs/found/Q616.md] records as inert on a write that never touches
/// `Covenant`, and the three viewer paths already leave it out.
///
/// The order is the console handlers' and **not** the viewer water path's
/// (753-755): this one stores before it fans out, like the two terrain methods
/// (681-683, 710-712), and it resends the handshake where that path sends
/// `RegionInfo` to every client instead. A console water command therefore
/// reaches the viewers through the handshake, which Q622's path does not.
async fn write_console_job(
    frame: &TerrainFrame,
    write: ferroan_scene::ConsoleWrite,
    store: Option<&ObjectStore>,
    region: Uuid,
) -> Result<(), String> {
    let moved = frame
        .write_console(write)
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    // 122, 160, 183, 238: `RegionSettings.Save()`, the read-modify-write the
    // other four jobs run. A console water command assigns `WaterHeight` alone
    // (181), so only that job takes the water row; the three terrain setters
    // never reach the water model and take the four terrain fields.
    if let Some(water) = moved.water.as_ref() {
        save_water_row(store, region, water).await?;
    } else {
        save_terrain_row(store, region, &moved.terrain).await?;
    }
    // 124, 162, 185, 240: `sendRegionHandshakeToAll()` (205-208), the walk over
    // every open client. The packet is built from the terrain settings, so the
    // water command resends the terrain it did not move.
    frame
        .send_region_handshake_to_all(moved.terrain)
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// One (260) water packet end to end (Q622): the model write and the
/// `SetWaterLevel` decision on the frame thread, then the pin's own tail in
/// the method's own order — `SendRegionInfoPacketToAll()` (753),
/// `RegionSettings.Save()` (754) and `TriggerRegionInfoChange()` (755), the
/// last of which is the covenant-only trigger [docs/found/Q616.md] records as
/// inert and which this path, like the two terrain methods, leaves out.
///
/// The order is the method's and **not** the terrain methods' (681-683,
/// 710-712): this path fans out before it stores. An argument that is not
/// finite returns at 728-729 and runs none of the three.
async fn write_water_job(
    frame: &TerrainFrame,
    write: WaterWrite,
    store: Option<&ObjectStore>,
    region: Uuid,
) -> Result<(), String> {
    let applied = frame
        .write_water(write)
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    let WaterApplied::Done(done) = applied else {
        // 728-729: the method returned before the first assignment, so there
        // is no packet to send and no row to store.
        return Ok(());
    };
    // 753: `SendRegionInfoPacketToAll()` (2202-2209), the `RegionInfo` packet
    // carrying the three fields the write just moved, to every open client.
    frame
        .send_region_info_to_all()
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    // 754: `RegionSettings.Save()`.
    save_water_row(store, region, &done.settings).await?;
    Ok(())
}

/// `RegionSettings.Save()` (754) for the water write: the row takes the three
/// fields the live model now holds.
async fn save_water_row(
    store: Option<&ObjectStore>,
    region: Uuid,
    settings: &RegionInfoSettings,
) -> Result<(), String> {
    save_settings_row(store, region, "water", |row| {
        row.water_height = settings.water_height;
        row.terrain_raise_limit = settings.terrain_raise_limit;
        row.terrain_lower_limit = settings.terrain_lower_limit;
    })
    .await
}

/// One (260) terrain packet end to end: every block in the packet's order,
/// each with the pin's own three tail steps (`EstateManagementModule.cs`
/// 681-683, 710-712). A block the pin refuses — a zero UUID (637-638) or a
/// corner outside 0 to 3 (656-657, 676-677, 706-707) — runs none of the
/// three, and the walk goes on, which is what [`TerrainApplied::Ignored`]
/// answers. A block that lands saves the row and resends the handshake to
/// every open client before the next block is applied, so a packet of several
/// corners is several handshakes, as the pin's `foreach` makes it.
async fn write_terrain_job(
    frame: &TerrainFrame,
    job: &TerrainWriteJob,
    store: Option<&ObjectStore>,
    region: Uuid,
) -> Result<(), String> {
    for write in job.writes.iter().copied() {
        let applied = frame
            .write_terrain(write)
            .map_err(|error| error.to_string())?
            .wait()
            .await
            .map_err(|error| error.to_string())?;
        let TerrainApplied::Moved(terrain) = applied else {
            continue;
        };
        save_terrain_row(store, region, &terrain).await?;
        frame
            .send_region_handshake_to_all(terrain)
            .map_err(|error| error.to_string())?
            .wait()
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// `RegionSettings.Save()` (681, 710) for the terrain write: the row takes the
/// four terrain fields the live settings hold.
async fn save_terrain_row(
    store: Option<&ObjectStore>,
    region: Uuid,
    terrain: &TerrainSettings,
) -> Result<(), String> {
    save_settings_row(store, region, "terrain", |row| {
        row.terrain_textures = terrain.textures;
        row.terrain_pbr = terrain.pbr;
        row.terrain_start_heights = terrain.start_heights;
        row.terrain_height_ranges = terrain.height_ranges;
    })
    .await
}

/// The read-modify-write every `RegionSettings.Save()` on this worker is:
/// open the region's row, hand it to `apply`, and store it (Q621's terrain
/// write at 681 and 710, Q616's region-info write at 565 and 628, Q622's
/// water write at 754). The pin persists the whole in-memory object, so the
/// row takes the model's values — including a field an earlier write left in
/// memory and this one never named — and not the job's own.
///
/// Two refusals, and both let the caller's fan-out run: no store configured
/// is the pin's `OnSave?.Invoke` with no subscriber, and a store with no row
/// for this region has nothing to modify — the read returned `None`, and a
/// row cannot be invented here — so the save is skipped and logged rather
/// than answered as a failure the model did not earn. The pin's settings
/// object is never missing (a lazy getter over fresh C# initialisers), so its
/// fan-out runs unconditionally (docs/found/Q616.md).
async fn save_settings_row(
    store: Option<&ObjectStore>,
    region: Uuid,
    what: &str,
    apply: impl FnOnce(&mut ferroan_scene::RegionSettings),
) -> Result<(), String> {
    let Some(store) = store else {
        return Ok(());
    };
    let row = match open_region_settings(&store.connection, region, store.kind).await {
        Ok(SettingsSource::Row(Some(row))) => Some(*row),
        Ok(SettingsSource::Row(None)) => {
            tracing::warn!(
                "ferroan-region: the {what} write skipped its save, the store has no row for {region}"
            );
            None
        }
        Err(error) => return Err(format!("the settings store read failed: {error}")),
    };
    let Some(mut row) = row else {
        return Ok(());
    };
    apply(&mut row);
    store_region_settings_on(&store.connection, store.kind, &row)
        .await
        .map_err(|error| format!("the settings store write failed: {error}"))
}

/// One (260) `estatechangecovenantid` packet end to end (Q724): every id in
/// the packet's order, each with the pin's tail — the model move and
/// `Save()` (`EstateManagementModule.cs` 793-795). The pin's third step,
/// `TriggerRegionInfoChange()` (796), fires `OnRegionInfoChange`, whose only
/// subscriber is `EstateModule.OnRegionInfoChange`'s covenant check
/// (`EstateModule.cs` 164-184), and that check's only effect is the estate
/// connector's post to the estate's other regions (Q725): [`run_job`]'s
/// covenant leg runs `EstateConnector::on_region_info_change` here, after
/// each id's save, reading the live model the way the pin's check reads the
/// scene's. A refusal — the queue full, the worker gone — is logged and
/// carried on from: the save stays landed, as the pin's `FireAndForget`
/// leaves the write behind it. Unlike the region-info and terrain tails
/// nothing is fanned out: viewers in the region are not pushed, the row's own
/// words. A failing id stops the walk, as the pin's escaping exception does:
/// the ids behind it are not written, and neither is their trigger.
async fn write_covenant_job(
    frame: &TerrainFrame,
    job: &CovenantWriteJob,
    store: Option<&ObjectStore>,
    region: Uuid,
    connector: Option<&Arc<EstateConnector>>,
) -> Result<(), String> {
    for id in job.ids.iter().copied() {
        let settings = frame
            .write_covenant(id, job.at)
            .map_err(|error| error.to_string())?
            .wait()
            .await
            .map_err(|error| error.to_string())?;
        save_covenant_row(store, region, &settings).await?;
        // `TriggerRegionInfoChange()` (796): the covenant check posts the new
        // id to the estate's other regions. The connector reads the live
        // model, so it sees this id and dedups against the known record.
        if let Some(connector) = connector
            && let Err(error) = connector.on_region_info_change().await
        {
            tracing::warn!(
                "ferroan-region: the covenant write was not sent to the estate: {error}"
            );
        }
    }
    Ok(())
}

/// `RegionSettings.Save()` (795) for the covenant write: the row takes the
/// model's twelve fields, the same read-modify-write as the region-info save
/// in [`write_job`], on the same worker, and with the same two refusals — no
/// store configured is the pin's `OnSave?.Invoke` with no subscriber, and a
/// store with no row for this region has nothing to modify, so the save is
/// skipped and logged (the pin's settings object is never missing).
async fn save_covenant_row(
    store: Option<&ObjectStore>,
    region: Uuid,
    settings: &RegionInfoSettings,
) -> Result<(), String> {
    let Some(store) = store else {
        return Ok(());
    };
    let row = match open_region_settings(&store.connection, region, store.kind).await {
        Ok(SettingsSource::Row(Some(row))) => Some(*row),
        Ok(SettingsSource::Row(None)) => {
            tracing::warn!(
                "ferroan-region: the covenant write skipped its save, the store has no row for {region}"
            );
            None
        }
        Err(error) => return Err(format!("the settings store read failed: {error}")),
    };
    let Some(mut row) = row else {
        return Ok(());
    };
    settings.apply_row(&mut row);
    store_region_settings_on(&store.connection, store.kind, &row)
        .await
        .map_err(|error| format!("the settings store write failed: {error}"))
}

/// One (260) `telehub` command end to end (Q743): the frame's half of
/// `HandleOnEstateManageTelehub` (`EstateManagementModule.cs` 1573-1616) and
/// then the `RegionSettings.Save()` its `TelehubManager` call ends with
/// (48-91). The two legs are one job because the pin's handler runs them on one
/// thread with nothing interleaved, and because the frame leg is the only one of
/// the seven that can answer that it stored nothing: a command whose addressed
/// part is not in the scene, or a `spawnpoint remove` index the pin's unchecked
/// `RemoveAt` (`RegionSettings.cs` 503) would have thrown on. Either refusal
/// stops the save, as the pin's own `return` does, and is logged here in place
/// of the exception the pin's packet queue would have swallowed.
///
/// No fan-out and no trigger that reaches a subscriber, for the reason
/// [`RegionWriteJob::SettingsSave`] gives. The pin raises nothing after the
/// save: `OnEstateManageTelehub` is invoked once, at `LLClientView.cs` 11286,
/// and `TelehubManager`'s four methods call `RegionSettings.Save()` and nothing
/// else.
async fn write_telehub_job(
    frame: &TerrainFrame,
    job: &ferroan_scene::telehub::TelehubInput,
    store: Option<&ObjectStore>,
    region: Uuid,
) -> Result<(), String> {
    let outcome = frame
        .telehub_command(job.clone())
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    if let Some(stop) = outcome.stopped {
        tracing::warn!(
            "ferroan-region: the telehub {stop:?} refused the write, the command stored nothing"
        );
        return Ok(());
    }
    match outcome.saved {
        // A command that reached 1614 without running a `Save()` — `info ui`, an
        // unknown word, a `delete` or a spawn-point command the guards at
        // `TelehubManager.cs` 59-60, 70-75 and 86-87 returned from — has no row
        // to write. The reply still went out, from the frame leg, and the two
        // columns the answer carries are the ones already installed.
        false => Ok(()),
        true => save_telehub_row(store, region, &outcome.state).await,
    }
}

/// `RegionSettings.Save()` (`TelehubManager.cs` 53, 64, 80 and 90) for the
/// telehub write: the two columns the command left, `TelehubObject` and
/// `l_SpawnPoints` (`RegionSettings.cs` 481-484, 486-517), in one
/// read-modify-write of one row through [`save_settings_row`], on the same
/// worker and with the same two refusals as the paths beside it.
///
/// Both columns ride together because all four `TelehubManager` methods assign
/// both and save once: `Connect` (50-53) clears the list and assigns the object,
/// `Disconnect` (62-64) nils the object and clears the list, and the two
/// spawn-point methods (79 and 89) assign the list and leave the object. A row
/// written from one column alone would leave the two disagreeing, which is a
/// state none of the four can leave `RegionSettings` in.
///
/// Q219b's OAR load writes `TelehubObject` through
/// [`RegionWriteJob::SettingsSave`] and not here: an archive carries the column
/// and no list, and that leg is unchanged by this row.
async fn save_telehub_row(
    store: Option<&ObjectStore>,
    region: Uuid,
    save: &ferroan_scene::telehub::TelehubSave,
) -> Result<(), String> {
    save_settings_row(store, region, "telehub", move |row| {
        row.telehub_object = save.telehub_object;
        row.spawn_points = save.spawn_points.clone();
    })
    .await
}

/// The pin's three tail steps, in the pin's order.
async fn write_job(
    frame: &TerrainFrame,
    write: &RegionInfoWrite,
    stage: WriteStage,
    store: Option<&ObjectStore>,
    region: Uuid,
) -> Result<(), String> {
    // The in-place mutation of `Scene.RegionInfo.RegionSettings` (543-563,
    // 580-627): the frame thread applies the write to the installed model and
    // answers with the post-write model, which the save below persists.
    let settings = frame
        .write_region_info(write.clone())
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    if stage == WriteStage::ModelOnly {
        // The throw path stopped before `Save()` (597, 609): no store, no
        // trigger, no fan-out. The model keeps the keys assigned before the
        // throw, and the next full write's save carries them (docs/found/
        // Q616.md's half-write entry).
        return Ok(());
    }
    // `RegionSettings.Save()` (565, 628). The pin persists the whole
    // in-memory object, so the row takes the model's ten fields — not the
    // job's own: a throwing write left its prefix in the model, and this
    // save is where the pin would store it. The two refusals and the fall
    // through to the fan-out are [`save_settings_row`]'s, and the fan-out at
    // 631 runs unconditionally below (docs/found/Q616.md).
    save_settings_row(store, region, "region info", |row| settings.apply_row(row)).await?;
    // `SendRegionInfoPacketToAll()` (568, 631): every client gets the new
    // `RegionInfo` packet. The count is the frame's own answer and nothing
    // reads it here; a region with no clients fans out to nobody.
    frame
        .send_region_info_to_all()
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Answers the `DispatchRegionInfo` cap for one region.
pub struct RegionInfoWriteCaps {
    /// The region frame, for the presence lookup and the write queue's frame
    /// side. `None` before the frame is up: the handler answers 501, the
    /// pin's no-estate-module answer (`DispatchRegionInfo.cs` 36-40), because
    /// there is no scene to look a presence up in or write to.
    frame: Option<Arc<TerrainFrame>>,
    /// `Scene.RegionInfo.AgentCapacity`, the clamp's upper bound (598-601).
    agent_capacity: i32,
    /// The write queue. Both write paths share one worker.
    jobs: mpsc::Sender<RegionWriteJob>,
    /// The estate gate, bound after the estate store loads. Unbound, the
    /// handler fails closed to 501: the pin's gate always exists beside the
    /// module, and a region that serves caps before binding it has a wiring
    /// bug rather than a rule to answer from.
    gate: Arc<OnceLock<StaffGate>>,
}

impl RegionInfoWriteCaps {
    pub fn new(
        frame: Option<Arc<TerrainFrame>>,
        agent_capacity: i32,
        jobs: mpsc::Sender<RegionWriteJob>,
        gate: Arc<OnceLock<StaffGate>>,
    ) -> Self {
        Self {
            frame,
            agent_capacity,
            jobs,
            gate,
        }
    }

    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// The handler, in the pin's order.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != CAP_NAME {
            return CapAnswer::miss();
        }
        // SimpleOSDMapHandler.Handle 91-95, and DispatchRegionInfo 17 again:
        // a method other than POST is 404.
        if exchange.method != "POST" {
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        // The body deserializes per the pin's 15-byte header sniff
        // (OSDParser.Deserialize); a parse failure is the handler's 400
        // (99-105), a body that is not a map the 400 at 106, and a map with
        // fewer than three keys DispatchRegionInfo's 400 (24).
        let Some(parsed) = parse_body(&exchange.body) else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        let Llsd::Map(map) = &parsed else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        if map.len() < 3 {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        }
        let Some(frame) = &self.frame else {
            // DispatchRegionInfo 36-40: no estate module is 501. Moved ahead
            // of the presence check because the lookup needs the scene
            // (docs/found/Q616.md).
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        // DispatchRegionInfo 30, first half: `TryGetScenePresence`. The
        // pin's lookup is a plain dictionary read that cannot fail
        // (`SceneGraph.cs` 1066-1080); the frame's can, when it has stopped,
        // and that is a server fault rather than an absent agent, so it is
        // the 500 the handler's catch would give.
        let present = match frame.presence(exchange.agent_id) {
            Ok(pending) => match pending.wait().await {
                Ok(present) => present,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the DispatchRegionInfo presence read failed: {error}"
                    );
                    return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
                }
            },
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the DispatchRegionInfo presence read failed: {error}"
                );
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        if present.is_none() {
            return status(StatusCode::UNAUTHORIZED, Vec::new());
        }
        // DispatchRegionInfo 30, second half: `CanIssueEstateCommand`, and
        // 36-40's module gate for the unbound case above.
        let Some(gate) = self.gate.get() else {
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        if !gate.can_issue_estate_command(exchange.agent_id) {
            return status(StatusCode::UNAUTHORIZED, Vec::new());
        }
        // SetRegionInfobyCap (571-631), with the exception its coercions can
        // throw modelled: the keys before the throw stay assigned, the keys
        // after it are never reached, and the job moves the model only.
        let outcome = set_region_info_by_cap(map, self.agent_capacity);
        let (reply, answer) = oneshot::channel();
        let job = RegionWriteJob::Info(RegionInfoWriteJob {
            write: outcome.write,
            stage: if outcome.threw {
                WriteStage::ModelOnly
            } else {
                WriteStage::Full
            },
            reply: Some(reply),
        });
        // The pin writes synchronously here; Ferroan queues, and a queue
        // past its bound is refused with the readout. The (260) path drops
        // the same way (main.rs), as the pin's packet queue drops a job.
        match self.jobs.try_send(job) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                refuse(
                    REGION_INFO_WRITES,
                    Kind::Hard,
                    WRITE_QUEUE as u64,
                    WRITE_QUEUE as u64 + 1,
                    "region-info",
                );
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                tracing::warn!(
                    "ferroan-region: the region info write worker is gone; the DispatchRegionInfo write was dropped"
                );
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        }
        // The worker answers when the write has run. The pin's answer comes
        // after its synchronous write; waiting keeps the HTTP response on
        // the far side of the model move, the store and the fan-out.
        match answer.await {
            Ok(Ok(())) if outcome.threw => {
                // The throw path: the model holds the keys assigned before
                // the exception and the answer is the 500 the handler's
                // catch gives (SimpleOSDMapHandler.cs 122-130), which the
                // pin logs nowhere.
                status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
            }
            Ok(Ok(())) => status(StatusCode::OK, Vec::new()),
            // The worker logged the failure where it happened.
            Ok(Err(_)) => status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new()),
            Err(_) => {
                tracing::warn!(
                    "ferroan-region: the region info write worker dropped a DispatchRegionInfo job before answering"
                );
                status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
            }
        }
    }
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

/// Which of the three framed readers the sniff picks, or `None` for the body
/// that names no header at all and falls through to LitJson.
///
/// `OSDParser.Deserialize` compares the first 15 bytes case-sensitively
/// against its header constants, and the three arms are its own branches in
/// its own order. The binary header is matched **spaced**: the
/// pin's serializer writes the unspaced `<?llsd/binary?>`, which names no arm
/// and falls through to LitJson, where it throws — a row
/// [`the_sniff_picks_the_parser_like_the_pin`] records and Q919's third finding
/// measured on both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Framed {
    Xml,
    Notation,
    Binary,
}

/// The sniff itself, and the only copy of its prefix table in the crate.
fn sniff(body: &[u8]) -> Option<Framed> {
    if body.starts_with(b"<llsd>") || body.starts_with(b"<?xml") || body.starts_with(b"<? llsd/xml")
    {
        Some(Framed::Xml)
    } else if body.starts_with(b"<? llsd/notatio") {
        Some(Framed::Notation)
    } else if body.starts_with(b"<? llsd/binary") {
        Some(Framed::Binary)
    } else {
        None
    }
}

/// Whether the sniff names a framed reader, so a caller carrying the fourth arm
/// can tell a body the pin would read with LitJson from one it would not.
///
/// The fourth arm is not one decision and belongs to each cap rather than to
/// this module: [`parse_body`]'s callers answer 400 for it and their fixtures
/// record that refusal (docs/found/Q616.md, docs/found/Q669.md), while the build
/// window's three cost caps and the saved-item offer read it through the port of
/// `OSDParser.DeserializeJson` and answer what the pin answers (Q919's third
/// finding and Q880's first ground,
/// [`crate::object_costs::deserialize_body`]). Those callers ask a
/// framed body of [`parse_body`] and an unframed one of their own JSON arm, so a
/// body that sniffs to XML and then fails to parse is the 400 and never reaches
/// the JSON arm — the pin's own order, its XML reader's catch answering an undef
/// rather than throwing and an undef cast to `OSDMap` throwing into `Handle`'s
/// catch.
pub(crate) fn sniffs_framed(body: &[u8]) -> bool {
    sniff(body).is_some()
}

/// The pin's body sniff: the first 15 bytes, compared
/// case-sensitively, pick the parser — `OSDParser.Deserialize`'s header
/// constants and branches — through [`sniff`]. Anything else is the JSON
/// fallback, which the pin parses with LitJson and these caps do not: those
/// bodies answer 400 here (docs/found/Q616.md). A body shorter than the header
/// fails every test and lands in the same 400, as the pin's does.
///
/// `pub(crate)` because Q669's `UpdateExperience` reads a body through the
/// same call; the refusal a `None` answers is each cap's own, the pin's
/// handler throwing differently in the two places.
pub(crate) fn parse_body(body: &[u8]) -> Option<Llsd> {
    match sniff(body) {
        Some(Framed::Xml) => from_xml(body).ok(),
        Some(Framed::Notation) => from_notation(body).ok(),
        Some(Framed::Binary) => from_binary(body).map(|(value, _)| value).ok(),
        None => None,
    }
}

/// The one exception the pin's coercions throw. `OSDBinary.AsInteger`
/// (StructuredData.cs 1727-1730) reads `value[3]` with no length guard —
/// the base's `< 4` guard at 168-171 is dead code behind the override — so
/// a binary shorter than four bytes throws `IndexOutOfRangeException` out
/// of `SetRegionInfobyCap` and the handler's catch answers 500.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoercionThrow {
    IndexOutOfRange,
}

/// `OSD.AsBoolean` (StructuredData.cs 95-129) with the overrides the
/// variants carry. Every row is measured in
/// fixtures/region-write/cases/coerce.txt (`coerce bool` lines), taken from
/// the assemblies the pin links. The pin's `OSDUTF8` variant has no ferroan
/// form and coerces identically to `String` here (the two cases differ only
/// in casing comparison, and both reject the empty string, `"0"` and
/// `"false"`).
pub(crate) fn osd_bool(value: &Llsd) -> bool {
    match value {
        Llsd::Boolean(flag) => *flag,
        Llsd::Integer(number) => *number != 0,
        // `!Double.IsNaN(d) && d != 0` (102-104): NaN is false, and so is
        // negative zero, which `!= 0` alone would pass.
        Llsd::Real(number) => !number.is_nan() && *number != 0.0,
        // OSDString's override (1470-1479): the empty string, `"0"` and
        // `"false"` under invariant ignore-case culture are false, and
        // everything else — `"yes"`, `"False "`, `"true"` — is true.
        Llsd::String(text) => {
            !(text.is_empty() || text == "0" || text.eq_ignore_ascii_case("false"))
        }
        Llsd::Uuid(agent) => !agent.is_nil(),
        Llsd::Map(map) => !map.is_empty(),
        Llsd::Array(items) => !items.is_empty(),
        // Date, Binary, Uri and Undef fall to the default (126-127).
        _ => false,
    }
}

/// `OSD.AsInteger` (StructuredData.cs 132-186) with the overrides. Every
/// row is measured in fixtures/region-write/cases/coerce.txt (`coerce int`
/// lines). The pin's `OSDLong` has no ferroan form — `Llsd::Integer` is
/// 32-bit — so its unchecked `(int)value` wrap (1224; fixture rows
/// `Long:max` and `Long:min`) is unreachable here; a body carrying a
/// 64-bit integer is a divergence of the parsers, recorded in
/// docs/found/Q616.md.
///
/// `pub(crate)` because Q669's `UpdateExperience` reads `maturity` and
/// `properties` through the same `OSD.AsInteger()` (1053–1054).
pub(crate) fn osd_i32(value: &Llsd) -> Result<i32, CoercionThrow> {
    match value {
        Llsd::Boolean(flag) => Ok(i32::from(*flag)),
        Llsd::Integer(number) => Ok(*number),
        // OSDReal's override (1258-1267): NaN is 0, the bounds clamp, and
        // the rest is `Math.Round` — ties to even, which the fixture
        // confirms (2.5 → 2, 3.5 → 4, -2.5 → -2, -3.5 → -4).
        Llsd::Real(number) => {
            if number.is_nan() {
                Ok(0)
            } else if *number >= i32::MAX as f64 {
                Ok(i32::MAX)
            } else if *number <= i32::MIN as f64 {
                Ok(i32::MIN)
            } else {
                Ok(number.round_ties_even() as i32)
            }
        }
        // OSDString's override (1481-1487): `Double.TryParse` under the
        // current culture with `Float | AllowThousands`, then
        // `(int)Math.Floor` — floor, not the Real path's rounding — and the
        // .NET 10 saturating cast. The source copy at a3596616 shows the
        // two-argument default form here, which the fixture refutes:
        // `1,000` parses under these styles and the `Infinity` words answer
        // 0. A failed parse is 0, and a parsed NaN floors to NaN, which
        // casts to 0. The symbol retry feeds this too: U+221E parses to
        // +infinity, floors to +infinity and saturates the cast to
        // `i32::MAX`, `-U+221E` to `i32::MIN` (the fixture's
        // `coerce int String:<infty>` rows), and a padded NaN floors to 0
        // like every NaN.
        Llsd::String(text) => {
            Ok(parse_double_en_us(text).map_or(0, |parsed| parsed.floor() as i32))
        }
        // OSDBinary's override (1727-1730): the big-endian first four
        // bytes, and the throw below four.
        Llsd::Binary(bytes) => {
            if bytes.len() < 4 {
                return Err(CoercionThrow::IndexOutOfRange);
            }
            let mut head = [0_u8; 4];
            head.copy_from_slice(&bytes[..4]);
            Ok(i32::from_be_bytes(head))
        }
        // OSDArray's override (2189-2197): fewer than four elements is 0;
        // otherwise the first four coerce recursively, wrap to bytes, and
        // combine big-endian. The recursion carries the binary throw.
        Llsd::Array(items) => {
            if items.len() < 4 {
                return Ok(0);
            }
            let mut head = [0_u8; 4];
            for (slot, element) in head.iter_mut().zip(&items[..4]) {
                *slot = osd_i32(element)? as u8;
            }
            Ok(i32::from_be_bytes(head))
        }
        // OSDDate's override (1601-1604) through
        // `Utils.DateTimeToUnixTime`: `(int)(uint)(time - epoch).TotalSeconds`.
        // The fixture's Date rows show .NET 10 clamps a negative double to
        // 0 and saturates past `uint::MAX` to it, and the `(int)` of that
        // wraps — exactly Rust's saturating `as u32` followed by a wrapping
        // `as i32`. Ferroan holds the tick count, so the seconds are the
        // ticks over ten million.
        Llsd::Date(ticks) => Ok((*ticks as f64 / 1e7) as u32 as i32),
        // UUID, Map, Uri and Undef fall to the default (183-184).
        _ => Ok(0),
    }
}

/// `OSD.AsReal` (StructuredData.cs 406-429) with the overrides. Every row
/// is measured in fixtures/region-write/cases/coerce.txt (`coerce real`
/// lines). No clamping and no NaN handling: the Real variant passes
/// through, the String variant parses or answers 0, and Date, Binary, Map,
/// UUID, Uri and Undef fall to the default.
fn osd_f64(value: &Llsd) -> f64 {
    match value {
        Llsd::Boolean(flag) => {
            if *flag {
                1.0
            } else {
                0.0
            }
        }
        Llsd::Integer(number) => *number as f64,
        Llsd::Real(number) => *number,
        Llsd::String(text) => parse_double_en_us(text).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// The white characters .NET's number parsers skip: U+0009 through U+000D
/// and U+0020, and nothing else. The fixture's `unicode` and `coerce` rows
/// measure `Double.TryParse` under the coercion's styles refusing a leading
/// or trailing U+0085, U+00A0, U+2003 or U+3000 that `str::trim` would
/// take — a cap body's `agent_limit` `"\u{A0}5"` therefore answers 0 and the
/// clamp takes the capacity itself (docs/found/Q616.md) — while U+000B,
/// U+000C and U+000D parse. The set is ASCII, so no UTF-8 continuation
/// byte can match it. `ferroan-client`'s (260) conversion carries the same
/// helper for the same measurement.
fn is_dotnet_white(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ')
}

/// `String.Trim` under the .NET number parser's white set, where
/// [`str::trim`] takes every Unicode `White_Space` character. The number
/// grammar trims with this; the symbol words [`parse_symbol_word`] retry on
/// `value.Trim()`, which is [`str::trim`]'s own set.
pub(crate) fn dotnet_trim(text: &str) -> &str {
    text.trim_matches(is_dotnet_white)
}

/// The symbol words .NET's `Double.TryParse` retries when the number
/// grammar fails, measured under en-US (the review's .NET 10 probe and the
/// fixture's `coerce real String:<nbsp>NaN` / `<infty>` rows): the text
/// `string.Trim()` — every `char.IsWhiteSpace` character, the set
/// [`str::trim`] takes — minus one optional leading sign, matched against
/// the culture's symbols. en-US `NaNSymbol` is `NaN` in any case and the
/// sign does not change NaN; `PositiveInfinitySymbol` is U+221E, so the
/// symbol alone answers +infinity and a leading sign flips it, and
/// `NegativeInfinitySymbol` `-U+221E` is the signed match. The words
/// `Infinity` and `inf` are not the en-US symbols and match nothing (the
/// fixture answers 0 for them), the case fold is ASCII so the fullwidth
/// `nan` matches nothing, the sign must sit beside the symbol (a U+00A0
/// before the sign leaves `-nan` to parse, a U+00A0 between the sign and
/// the symbol does not: interior white is not trimmed twice), and neither
/// symbol concatenates.
fn parse_symbol_word(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let (negative, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    if rest.eq_ignore_ascii_case("nan") {
        return Some(f64::NAN);
    }
    if rest == "\u{221E}" {
        return Some(if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    None
}

/// `Double.TryParse` with `NumberStyles.Float | NumberStyles.AllowThousands`
/// under the en-US culture, as the pin's String coercions measure: the
/// `coerce int String` and `coerce real String` rows of
/// fixtures/region-write/cases/coerce.txt, generated from the assemblies
/// the pin links. The pin's coercion runs under the *current* culture; Ferroan
/// parses en-US always and records the difference in docs/found/Q616.md.
///
/// .NET runs this in two stages, and the fixture measures both. The number
/// grammar takes the text with the parser's own white set (below); when the
/// grammar fails, the culture's symbol words are retried on `value.Trim()`,
/// which trims every Unicode `White_Space` character ([`parse_symbol_word`]),
/// with one optional leading sign. The two stages are disjoint (the symbols
/// carry no digits), so their order is unobservable; the fixture's
/// `coerce real String:<nbsp>NaN` and `<infty>` rows pin the retry, and
/// `<nbsp>5` pins that the grammar keeps the narrower white set.
///
/// The grammar the measurement pins: surrounding whitespace trims — the
/// .NET parser's set above, and no trailing sign, `NumberStyles.Float`
/// carrying `AllowLeadingSign` but not `AllowTrailingSign` (the fixture's
/// `coerce int String:5-` and `convert260` rows pin the refusal); one
/// leading sign; the `nan` word and the infinity symbol are not part of this
/// grammar ([`parse_symbol_word`] matches them on the Unicode trim, the
/// retry the two-stage measurement shows); the `infinity` words and `inf` do
/// **not** parse under these styles — the fixture answers 0 for every
/// one of them, although .NET's default styles take the words; one
/// `e`/`E` exponent whose tail is an optional sign and digits to the end, an
/// overflowing mantissa like `1e400` parsing to infinity; a mantissa of
/// ASCII digits with at most one dot; and group commas skipped only in the
/// integer part and only after a digit, so
/// `1,00` is 100 and `,100`, `1.000,5` and `1,000.5,` do not parse. At
/// least one digit is required.
pub(crate) fn parse_double_en_us(text: &str) -> Option<f64> {
    // The symbol retry runs first: the two stages are disjoint, so the
    // order is unobservable, and the fixture pins both sides of it.
    if let Some(symbol) = parse_symbol_word(text) {
        return Some(symbol);
    }
    let text = dotnet_trim(text);
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(index) => {
            let (mantissa, tail) = rest.split_at(index);
            let mut exponent = String::new();
            let mut digits = &tail[1..];
            if let Some(stripped) = digits.strip_prefix('-') {
                exponent.push('-');
                digits = stripped;
            } else if let Some(stripped) = digits.strip_prefix('+') {
                digits = stripped;
            }
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            exponent.push_str(digits);
            (mantissa, Some(exponent))
        }
        None => (rest, None),
    };
    let mut digits = String::with_capacity(mantissa.len());
    let mut saw_dot = false;
    let mut integer_digits = 0_usize;
    for character in mantissa.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
            if !saw_dot {
                integer_digits += 1;
            }
        } else if character == '.' {
            if saw_dot {
                return None;
            }
            saw_dot = true;
            digits.push('.');
        } else if character == ',' {
            // The lenient group separator: allowed in the integer part,
            // only after a digit, and skipped rather than counted.
            if saw_dot || integer_digits == 0 {
                return None;
            }
        } else {
            return None;
        }
    }
    if !digits.chars().any(|character| character.is_ascii_digit()) {
        return None;
    }
    let mut cleaned =
        String::with_capacity(digits.len() + exponent.as_deref().map_or(0, |ex| ex.len() + 1) + 1);
    if negative {
        cleaned.push('-');
    }
    cleaned.push_str(&digits);
    if let Some(exponent) = exponent {
        cleaned.push('e');
        cleaned.push_str(&exponent);
    }
    cleaned.parse::<f64>().ok()
}

/// `Maturity` from the level (558-563 and 610-617): 13 and below is 0, 21
/// and below is 1, above that 2. The fixture measures both walks: the
/// `cap bucket-sim_access-*` and `handler mature_*` lines.
fn bucket_maturity(level: i32) -> i32 {
    if level <= 13 {
        0
    } else if level <= 21 {
        1
    } else {
        2
    }
}

/// What [`set_region_info_by_cap`] made of a body: the write, and whether a
/// coercion threw and stopped the key walk.
struct CapOutcome {
    write: RegionInfoWrite,
    threw: bool,
}

/// `EstateManagementModule.SetRegionInfobyCap` (571-631): one optional key
/// per field, in the source's order, with the `agent_limit` clamp (598-601)
/// and the `sim_access` bucket (610-617) applied before the value lands.
/// The pin's `tmp is not null` test never fires on a parsed body — the
/// parsers produce undefined, not null — so a missing key is the only skip,
/// and `TryGetValue` is the map lookup below.
///
/// A coercion that throws stops the walk: the keys already assigned stay
/// assigned (the pin mutates the settings object key by key), the keys after
/// the throw are never reached, and `threw` tells the caller the job moves
/// the model only — the pin's exception escapes before `Save()`.
fn set_region_info_by_cap(map: &Map, capacity: i32) -> CapOutcome {
    let mut write = RegionInfoWrite::default();
    let mut threw = false;
    if let Some(value) = map.get("block_terraform") {
        write.block_terraform = Some(osd_bool(value));
    }
    if let Some(value) = map.get("block_fly") {
        write.block_fly = Some(osd_bool(value));
    }
    if let Some(value) = map.get("allow_damage") {
        write.allow_damage = Some(osd_bool(value));
    }
    if let Some(value) = map.get("allow_land_resell") {
        write.allow_land_resell = Some(osd_bool(value));
    }
    if let Some(value) = map.get("agent_limit") {
        match osd_i32(value) {
            Ok(max_agents) => {
                // 598-601: kept only above 1 and at most the capacity, and
                // the capacity itself otherwise.
                write.agent_limit = Some(if max_agents > 1 && max_agents <= capacity {
                    max_agents
                } else {
                    capacity
                });
            }
            Err(_) => threw = true,
        }
    }
    if !threw && let Some(value) = map.get("prim_bonus") {
        write.object_bonus = Some(osd_f64(value));
    }
    if !threw && let Some(value) = map.get("sim_access") {
        match osd_i32(value) {
            Ok(level) => write.maturity = Some(bucket_maturity(level)),
            Err(_) => threw = true,
        }
    }
    if !threw {
        if let Some(value) = map.get("restrict_pushobject") {
            write.restrict_pushing = Some(osd_bool(value));
        }
        if let Some(value) = map.get("allow_parcel_changes") {
            write.allow_land_join_divide = Some(osd_bool(value));
        }
        if let Some(value) = map.get("block_parcel_search") {
            write.block_show_in_search = Some(osd_bool(value));
        }
    }
    CapOutcome { write, threw }
}

/// The (260) `setregioninfo` write: `EstateSetRegionInfoHandler` (540-568)
/// on the nine converted parameters. Every field the handler assigns is
/// `Some` — the handler takes its arguments by value and has no "leave
/// alone" — and `block_show_in_search` has no parameter, so it stays `None`
/// (the handler never assigns it; 540-568 has no `BlockShowInSearch` line).
///
/// The double negation of `blockLandResell` (`LLClientView.cs` 11034 passes
/// `!convertParamStringToBool(param[3])`, and 546 stores `!blockLandResell`)
/// cancels to the parameter's own conversion, which is what
/// [`SetRegionInfoMessage::block_land_resell`] already inverts once.
pub fn write_from_message(message: &SetRegionInfoMessage, capacity: i32) -> RegionInfoWrite {
    let max_agents = i32::from(message.max_agents);
    RegionInfoWrite {
        block_terraform: Some(message.block_terraform),
        block_fly: Some(message.no_fly),
        allow_damage: Some(message.allow_damage),
        allow_land_resell: Some(!message.block_land_resell),
        restrict_pushing: Some(message.restrict_push_object),
        allow_land_join_divide: Some(message.allow_parcel_changes),
        block_show_in_search: None,
        agent_limit: Some(if max_agents > 1 && max_agents <= capacity {
            max_agents
        } else {
            capacity
        }),
        // 556: the handler's `float` parameter widens to the `double`
        // `ObjectBonus` holds. The narrowing to float already happened at
        // `LLClientView.cs` 11036, before the message was converted.
        object_bonus: Some(f64::from(message.object_bonus_factor)),
        maturity: Some(bucket_maturity(i32::from(message.mature_level))),
    }
}

/// The (260) `texturedetail` blocks as the writes
/// `SetEstateTerrainBaseTexture` (`EstateManagementModule.cs` 635-683) runs,
/// in the packet's order. `pbr` is the requesting viewer's
/// `ViewerFlags.TPBR` (640), resolved once for the packet because the flag is
/// the viewer's and not the block's; the corner and the id are already
/// converted (`LLClientView.cs` 11065-11066), and so is the refusal of a
/// corner outside 0 to 3, which the estate module answers with its `default:`
/// (656-657, 676-677) and [`TerrainWrite::apply`] repeats.
pub fn terrain_texture_writes(textures: &[TerrainTextureMessage], pbr: bool) -> Vec<TerrainWrite> {
    textures
        .iter()
        .map(|texture| TerrainWrite::Texture {
            corner: i32::from(texture.corner),
            texture: texture.texture,
            pbr,
        })
        .collect()
}

/// The (260) `textureheights` blocks as the writes
/// `SetEstateTerrainTextureHeights` (686-712) runs, in the packet's order.
/// No viewer flag rides these: the method's `client` parameter (686) is unused
/// in its body, and the two heights are already converted
/// (`LLClientView.cs` 11084-11085). The clamp is the elevation property's, not
/// the method's, and [`TerrainWrite::apply`] runs it.
pub fn terrain_height_writes(heights: &[TerrainHeightsMessage]) -> Vec<TerrainWrite> {
    heights
        .iter()
        .map(|height| TerrainWrite::Heights {
            corner: i32::from(height.corner),
            low: height.low,
            high: height.high,
        })
        .collect()
}

/// The mutex the two tests that move the `region.info-writes` refusal counter
/// share. `ferroan-diag`'s counter is keyed by limit and action alone, so the
/// route label that tells the cap path (`region-info`) from the estate console
/// (`console`) is in the log line and not readable back from `metrics()`; both
/// refuse under `("region.info-writes", "refuse")`. The two full-queue tests —
/// `a_full_queue_is_refused_with_the_readout` here and
/// `a_full_queue_is_refused_and_the_console_prints_nothing` in `estate_console`
/// — are the only ones in this crate's lib-test binary that move it, and libtest
/// runs their bodies in parallel against one process-global counter, so a
/// refusal from one landing between the other's `before` snapshot and its
/// re-read would satisfy an exact delta even when that read never reported. Each
/// holds this guard for its whole body, as the terrain and covenant bound
/// tests' guards do, which makes the console test's `before + 1` a claim about
/// its own refusal and not about whichever test happened to report last. It is
/// `tokio`'s mutex and not `std`'s because the cap test holds it across an
/// `.await`, where a `std` guard would trip `clippy::await_holding_lock`.
#[cfg(test)]
pub(crate) static INFO_WRITES_SERIAL: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estate_connector::{SendJob, connector_with};
    use ferroan_client::{
        CapGrantSet, CapTarget, CapsRegistry, TerrainHeightsMessage, TerrainTextureMessage,
    };
    use ferroan_llsd::{Map, to_binary, to_notation, to_xml};
    use ferroan_scene::{
        AvatarLook, AvatarPacket, DeleteRights, ObjectStoreKind, Presence, ViewerLink,
    };

    /// The capacity the clamp tables measure against (the fixture's world
    /// sets `AgentCapacity` to 100, and every `cap clamp-*` row clamps to
    /// it).
    const CAPACITY: i32 = 100;
    /// The test agent: present, and the estate owner of the test region.
    const AGENT: u128 = 9;
    /// The row `fixtures/db/sqlite/RegionStore.db` carries (the settings
    /// writer's own test region).
    fn stored_region() -> Uuid {
        Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap()
    }

    fn map_of(pairs: &[(&str, Llsd)]) -> Map {
        let mut map = Map::new();
        for (key, value) in pairs {
            map.insert((*key).to_owned(), value.clone());
        }
        map
    }

    fn body(pairs: &[(&str, Llsd)]) -> Vec<u8> {
        to_xml(&Llsd::Map(map_of(pairs)))
    }

    fn exchange(method: &str, body: Vec<u8>) -> CapExchange {
        exchange_for(Uuid::from_u128(AGENT), method, body)
    }

    fn exchange_for(agent: Uuid, method: &str, body: Vec<u8>) -> CapExchange {
        CapExchange {
            name: CAP_NAME.to_owned(),
            path: "/CAPS/x0000/".to_owned(),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: agent,
            peer: None,
        }
    }

    fn test_config(owner: Uuid) -> crate::config::RegionConfig {
        let base = "http://127.0.0.1:9000";
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Estates]\nDefaultEstateOwnerUUID={owner}\n"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        crate::config::RegionConfig::from_configs(&server, &regions).unwrap()
    }

    fn gate_for(owner: Uuid) -> Arc<OnceLock<StaffGate>> {
        let gate = Arc::new(OnceLock::new());
        // `OnceLock::set` answers `Err(StaffGate)`, which carries no `Debug`,
        // so the assertion is on the result rather than an unwrap.
        assert!(
            gate.set(StaffGate::from_config(&test_config(owner)))
                .is_ok()
        );
        gate
    }

    fn presence() -> Presence {
        Presence {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 16.0,
        }
    }

    async fn present_frame(agent: Uuid) -> Arc<TerrainFrame> {
        let frame = Arc::new(
            TerrainFrame::start_without_map()
                .expect("a region with no heightmap still starts a frame"),
        );
        frame
            .post_login(agent, presence(), agent)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    fn scratch_store(name: &str) -> (ferroan_testkit::TempDir, String) {
        let dir = ferroan_testkit::TempDir::new(&format!("ferroan-region-info-write-{name}"));
        let path = dir.path().join("RegionStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/RegionStore.db"),
            &path,
        )
        .unwrap();
        (
            dir,
            format!("URI=file:{};UseUTF16Encoding=True", path.display()),
        )
    }

    /// A frame, a present agent, a gate whose owner is that agent, an idle
    /// worker and the cap in front of them: the arrangement the 200 and 500
    /// paths need, with the store left to each test.
    /// Three keys, the handler's minimum (`DispatchRegionInfo.cs` 24).
    fn three_keys() -> Vec<(&'static str, Llsd)> {
        vec![
            ("block_terraform", Llsd::Boolean(true)),
            ("block_fly", Llsd::Boolean(false)),
            ("allow_damage", Llsd::Boolean(false)),
        ]
    }

    /// A frame with the agent present, a gate whose owner is that agent, an
    /// idle worker on the queue and the cap in front of them: the arrangement
    /// the 200 and 400 paths need. The worker outlives the call — dropping
    /// the handle detaches the task — and the store is left to the caller.
    struct Rig {
        caps: Arc<RegionInfoWriteCaps>,
        frame: Arc<TerrainFrame>,
    }

    async fn rig(store: Option<ObjectStore>) -> Rig {
        let agent = Uuid::from_u128(AGENT);
        let frame = present_frame(agent).await;
        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(Arc::clone(&frame), inbox, store, stored_region(), None);
        let caps = Arc::new(RegionInfoWriteCaps::new(
            Some(Arc::clone(&frame)),
            CAPACITY,
            jobs,
            gate_for(agent),
        ));
        Rig { caps, frame }
    }

    /// `OSD.AsBoolean` (StructuredData.cs 95-129) with the overrides, row
    /// by row against the `coerce bool` lines of
    /// fixtures/region-write/cases/coerce.txt, measured from the
    /// OpenMetaverse.StructuredData 1.2.9 the pin links. Every row here is
    /// one fixture line.
    #[test]
    fn the_bool_table_matches_the_pin() {
        let mut one_entry = Map::new();
        one_entry.insert("k".to_owned(), Llsd::Integer(1));
        let cases: Vec<(&str, Llsd, bool)> = vec![
            ("Boolean:1", Llsd::Boolean(true), true),
            ("Boolean:0", Llsd::Boolean(false), false),
            ("Integer:0", Llsd::Integer(0), false),
            ("Integer:1", Llsd::Integer(1), true),
            ("Integer:-3", Llsd::Integer(-3), true),
            ("Real:0", Llsd::Real(0.0), false),
            ("Real:2.5", Llsd::Real(2.5), true),
            // `!Double.IsNaN(d) && d != 0` (102-104): NaN is false although
            // `NaN != 0` alone would pass it.
            ("Real:NaN", Llsd::Real(f64::NAN), false),
            // Negative zero equals zero, so `d != 0` rejects it.
            ("Real:-0", Llsd::Real(-0.0), false),
            ("String:", Llsd::String(String::new()), false),
            ("String:0", Llsd::String("0".to_owned()), false),
            ("String:false", Llsd::String("false".to_owned()), false),
            ("String:FALSE", Llsd::String("FALSE".to_owned()), false),
            ("String:yes", Llsd::String("yes".to_owned()), true),
            ("String:true", Llsd::String("true".to_owned()), true),
            // The trailing space makes it a different string, and anything
            // outside the three rejects is true (OSDString 1470-1479).
            ("String:False ", Llsd::String("False ".to_owned()), true),
            (
                "UUID:non-nil",
                Llsd::Uuid(Uuid::parse_str("a3794f65-d89a-493e-935f-a84d4cb62320").unwrap()),
                true,
            ),
            ("UUID:nil", Llsd::Uuid(Uuid::nil()), false),
            ("Date", Llsd::Date(41_740_000_000_000_000), false),
            ("Map empty", Llsd::Map(Map::new()), false),
            ("Map", Llsd::Map(one_entry), true),
            ("Array empty", Llsd::Array(Vec::new()), false),
            ("Array", Llsd::Array(vec![Llsd::Integer(1)]), true),
            ("Binary", Llsd::Binary(vec![1]), false),
            ("Binary empty", Llsd::Binary(Vec::new()), false),
            ("URI", Llsd::Uri("http://x/".to_owned()), false),
            ("Undef", Llsd::Undef, false),
        ];
        for (label, value, expected) in cases {
            assert_eq!(osd_bool(&value), expected, "{label}");
        }
    }

    /// `OSD.AsInteger` (StructuredData.cs 132-186) with the overrides, row
    /// by row against the `coerce int` lines of
    /// fixtures/region-write/cases/coerce.txt. The pin's `OSDLong` rows (the
    /// unchecked `(int)value` wrap at 1224) have no ferroan form and are
    /// unreachable; `Llsd::Integer` is 32-bit.
    #[test]
    fn the_integer_table_matches_the_pin() {
        let cases: Vec<(&str, Llsd, Result<i32, CoercionThrow>)> = vec![
            ("Boolean:1", Llsd::Boolean(true), Ok(1)),
            ("Boolean:0", Llsd::Boolean(false), Ok(0)),
            ("Integer:42", Llsd::Integer(42), Ok(42)),
            ("Integer:-7", Llsd::Integer(-7), Ok(-7)),
            // The Real path rounds, ties to even (OSDReal 1258-1267), with
            // NaN at 0 and the bounds clamped before the rounding.
            ("Real:2.5", Llsd::Real(2.5), Ok(2)),
            ("Real:-2.5", Llsd::Real(-2.5), Ok(-2)),
            ("Real:2.4", Llsd::Real(2.4), Ok(2)),
            ("Real:3.5", Llsd::Real(3.5), Ok(4)),
            ("Real:-3.5", Llsd::Real(-3.5), Ok(-4)),
            ("Real:NaN", Llsd::Real(f64::NAN), Ok(0)),
            ("Real:1e300", Llsd::Real(1e300), Ok(i32::MAX)),
            ("Real:-1e300", Llsd::Real(-1e300), Ok(i32::MIN)),
            // The String path floors instead of rounding (OSDString
            // 1481-1487): 3.5 floors to 3 where the Real path rounds to 4.
            ("String:3.5", Llsd::String("3.5".to_owned()), Ok(3)),
            ("String:-3.2", Llsd::String("-3.2".to_owned()), Ok(-4)),
            // The binary form: the big-endian first four bytes (OSDBinary
            // 1727-1730), and the throw below four — the override dropped
            // the base's length guard (168-171).
            (
                "Binary:AAEAAA==",
                Llsd::Binary(vec![0x00, 0x01, 0x00, 0x00]),
                Ok(65536),
            ),
            (
                "Binary:AQI=",
                Llsd::Binary(vec![1, 2]),
                Err(CoercionThrow::IndexOutOfRange),
            ),
            (
                "Binary empty",
                Llsd::Binary(Vec::new()),
                Err(CoercionThrow::IndexOutOfRange),
            ),
            // The Date form (OSDDate 1601-1604 through DateTimeToUnixTime);
            // the tick count is 86400 seconds over ten million.
            ("Date:1970-01-02", Llsd::Date(864_000_000_000), Ok(86400)),
            // The array form (OSDArray 2189-2197): fewer than four elements
            // is 0 with the elements uncoerced, and otherwise the first four
            // wrap to bytes and combine big-endian.
            (
                "array3",
                Llsd::Array(vec![Llsd::Integer(7), Llsd::Integer(8), Llsd::Integer(9)]),
                Ok(0),
            ),
            // The count check precedes the coercion, so a short array whose
            // first element would throw answers 0 without throwing.
            (
                "array3 with a throwing first",
                Llsd::Array(vec![
                    Llsd::Binary(vec![1]),
                    Llsd::Integer(0),
                    Llsd::Integer(0),
                ]),
                Ok(0),
            ),
            (
                "array4 big-endian",
                Llsd::Array(vec![
                    Llsd::Integer(0),
                    Llsd::Integer(1),
                    Llsd::Integer(0),
                    Llsd::Integer(16),
                ]),
                Ok(65552),
            ),
            (
                "array4 wrapping to a byte",
                Llsd::Array(vec![
                    Llsd::Integer(300),
                    Llsd::Integer(0),
                    Llsd::Integer(0),
                    Llsd::Integer(0),
                ]),
                Ok(44 << 24),
            ),
            (
                "array4 negative to a byte",
                Llsd::Array(vec![
                    Llsd::Integer(-1),
                    Llsd::Integer(0),
                    Llsd::Integer(0),
                    Llsd::Integer(0),
                ]),
                Ok(255 << 24),
            ),
            // The recursion into the elements carries the binary throw.
            (
                "array4 with a throwing element",
                Llsd::Array(vec![
                    Llsd::Integer(0),
                    Llsd::Binary(vec![1]),
                    Llsd::Integer(0),
                    Llsd::Integer(0),
                ]),
                Err(CoercionThrow::IndexOutOfRange),
            ),
            // UUID, Map, Uri and Undef fall to the default (183-184).
            ("UUID", Llsd::Uuid(Uuid::from_u128(5)), Ok(0)),
            ("Map", Llsd::Map(Map::new()), Ok(0)),
            ("URI", Llsd::Uri("http://x/".to_owned()), Ok(0)),
            ("Undef", Llsd::Undef, Ok(0)),
        ];
        for case in cases {
            let (label, value, expected) = case;
            assert_eq!(osd_i32(&value), expected, "{label}");
        }
    }

    /// The String rows of the integer table, against the `coerce int
    /// String:*` rows of fixtures/region-write/cases/coerce.txt:
    /// `Double.TryParse` then `(int)Math.Floor`, the .NET 10 saturating
    /// cast, and a failed parse at 0. The floor is not the Real path's
    /// rounding: 3.5 floors to 3 and 2.5 to 2. Rows beyond the fixture's
    /// set (`5.`, `.5`, `+5`, `1e300`, `1e-2`, …) follow the same rules.
    #[test]
    fn the_string_integer_table_matches_the_pin() {
        let cases: Vec<(&str, i32)> = vec![
            ("5", 5),
            ("5.9", 5),
            ("-3.2", -4),
            ("abc", 0),
            ("", 0),
            ("1e2", 100),
            (" 5 ", 5),
            ("1,000", 1000),
            ("1,00", 100),
            ("1,000,", 1000),
            ("1,,00", 100),
            // The words: `nan` parses — and floors to 0 like every NaN —
            // while the `infinity` words and `inf` do not parse under these
            // styles and answer 0. The fixture refutes the default-style
            // reading, under which the infinity words would saturate.
            ("NaN", 0),
            ("-NaN", 0),
            ("+NaN", 0),
            ("nAn", 0),
            ("Infinity", 0),
            ("-Infinity", 0),
            ("infinity", 0),
            ("Infinity ", 0),
            ("inf", 0),
            ("5.", 5),
            (".5", 0),
            ("+5", 5),
            // The saturating cast: 2147483648 floors to itself and then
            // saturates, exactly as `(int)Math.Floor` does in .NET 10.
            ("2147483648", i32::MAX),
            ("-2147483649", i32::MIN),
            ("1e300", i32::MAX),
            ("-1e300", i32::MIN),
            ("2.5", 2),
            ("3.5", 3),
            ("-0", 0),
            ("1e-2", 0),
            ("  +1,234.50  ", 1234),
            ("12345678901234567890", i32::MAX),
            ("9223372036854775808", i32::MAX),
            ("1e400", i32::MAX),
            // The white inside and outside the parser's set and the trailing
            // sign: U+000B and U+000C parse and floor like any digit run,
            // the other four and the sign fail it and answer 0, so the cap's
            // `agent_limit` "\u{A0}5" clamps to the capacity itself (the
            // fixture's `coerce int String` rows for all nine).
            ("\u{A0}5", 0),
            ("5\u{A0}", 0),
            ("\u{3000}5", 0),
            ("\u{85}5", 0),
            ("\u{2003}5", 0),
            ("\u{b}5", 5),
            ("\u{c}5", 5),
            ("5-", 0),
            ("1.5-", 0),
            // The symbol retry's infinity symbol: U+221E parses to +infinity,
            // floors to +infinity and the saturating cast takes `i32::MAX`;
            // `-U+221E` to `i32::MIN` (the fixture's `coerce int String:<infty>`
            // rows). The padded NaN floors to 0 like every NaN, which a failed
            // parse answers too, so only the symbol rows tell the retry apart
            // on this path.
            ("\u{A0}NaN", 0),
            ("\u{221E}", i32::MAX),
            ("-\u{221E}", i32::MIN),
        ];
        for (text, expected) in cases {
            assert_eq!(
                osd_i32(&Llsd::String(text.to_owned())),
                Ok(expected),
                "String:{text:?}"
            );
        }
    }

    /// `OSD.AsReal` (StructuredData.cs 406-429) with the overrides, row by
    /// row against the `coerce real` lines of
    /// fixtures/region-write/cases/coerce.txt. No clamping and no NaN
    /// handling: the Real variant passes through and the default is 0.
    #[test]
    fn the_real_table_matches_the_pin() {
        let cases: Vec<(&str, Llsd, f64)> = vec![
            ("Boolean:1", Llsd::Boolean(true), 1.0),
            ("Boolean:0", Llsd::Boolean(false), 0.0),
            ("Integer:3", Llsd::Integer(3), 3.0),
            ("Integer:-2", Llsd::Integer(-2), -2.0),
            ("Real:1.5", Llsd::Real(1.5), 1.5),
            ("Real:0", Llsd::Real(0.0), 0.0),
            ("String:1.5", Llsd::String("1.5".to_owned()), 1.5),
            ("String:2", Llsd::String("2".to_owned()), 2.0),
            ("String:abc", Llsd::String("abc".to_owned()), 0.0),
            ("String:", Llsd::String(String::new()), 0.0),
            ("String:1e3", Llsd::String("1e3".to_owned()), 1000.0),
            // The fixture's word and overflow rows: the `nan` words parse
            // to NaN, the `infinity` words and `inf` do not parse and
            // answer 0, an overflowing mantissa parses to infinity, and
            // the group comma parses under these styles.
            ("String:NaN", Llsd::String("NaN".to_owned()), f64::NAN),
            ("String:-NaN", Llsd::String("-NaN".to_owned()), f64::NAN),
            ("String:nan", Llsd::String("nan".to_owned()), f64::NAN),
            ("String:Infinity", Llsd::String("Infinity".to_owned()), 0.0),
            (
                "String:-Infinity",
                Llsd::String("-Infinity".to_owned()),
                0.0,
            ),
            ("String:inf", Llsd::String("inf".to_owned()), 0.0),
            (
                "String:1e400",
                Llsd::String("1e400".to_owned()),
                f64::INFINITY,
            ),
            ("String:1,000", Llsd::String("1,000".to_owned()), 1000.0),
            (
                "String: +1,234.50 ",
                Llsd::String(" +1,234.50 ".to_owned()),
                1234.5,
            ),
            // The white inside and outside the parser's set and the trailing
            // sign: U+000B and U+000C parse to 5.0, the other four and the
            // sign fail and answer 0 (the fixture's `coerce real String`
            // rows for all nine).
            ("String:<nbsp>5", Llsd::String("\u{A0}5".to_owned()), 0.0),
            ("String:<ideo>5", Llsd::String("\u{3000}5".to_owned()), 0.0),
            ("String:<nel>5", Llsd::String("\u{85}5".to_owned()), 0.0),
            ("String:<emsp>5", Llsd::String("\u{2003}5".to_owned()), 0.0),
            ("String:<vtab>5", Llsd::String("\u{b}5".to_owned()), 5.0),
            ("String:<ff>5", Llsd::String("\u{c}5".to_owned()), 5.0),
            ("String:5-", Llsd::String("5-".to_owned()), 0.0),
            ("String:1.5-", Llsd::String("1.5-".to_owned()), 0.0),
            // The symbol retry (the review's FIX): a U+00A0- or U+3000-padded
            // NaN parses where the grammar's white set refuses the same
            // padding on a number, the sign must sit beside the symbol (the
            // `String:-<nbsp>nan` row fails), and the en-US infinity symbol
            // U+221E parses signed while the words `Infinity` and `inf` above
            // answer 0 (the fixture's `coerce real String` rows for all
            // nine).
            (
                "String:<nbsp>NaN",
                Llsd::String("\u{A0}NaN".to_owned()),
                f64::NAN,
            ),
            (
                "String:NaN<ideo>",
                Llsd::String("NaN\u{3000}".to_owned()),
                f64::NAN,
            ),
            (
                "String:<nbsp>-nan",
                Llsd::String("\u{A0}-nan".to_owned()),
                f64::NAN,
            ),
            (
                "String:-<nbsp>nan",
                Llsd::String("-\u{A0}nan".to_owned()),
                0.0,
            ),
            (
                "String:<infty>",
                Llsd::String("\u{221E}".to_owned()),
                f64::INFINITY,
            ),
            (
                "String:-<infty>",
                Llsd::String("-\u{221E}".to_owned()),
                f64::NEG_INFINITY,
            ),
            (
                "String:+<infty>",
                Llsd::String("+\u{221E}".to_owned()),
                f64::INFINITY,
            ),
            (
                "String:<nbsp><infty>",
                Llsd::String("\u{A0}\u{221E}".to_owned()),
                f64::INFINITY,
            ),
            (
                "String:<infty><infty>",
                Llsd::String("\u{221E}\u{221E}".to_owned()),
                0.0,
            ),
            ("Real:NaN", Llsd::Real(f64::NAN), f64::NAN),
            ("Real:Infinity", Llsd::Real(f64::INFINITY), f64::INFINITY),
            // The default family (425-427): Date, Binary, Map, UUID, Uri and
            // Undef all answer 0 (fixture rows).
            ("Date", Llsd::Date(864_000_000_000), 0.0),
            ("Binary", Llsd::Binary(vec![1, 2, 3, 4]), 0.0),
            ("Map", Llsd::Map(Map::new()), 0.0),
            ("UUID", Llsd::Uuid(Uuid::from_u128(5)), 0.0),
            ("URI", Llsd::Uri("http://x/".to_owned()), 0.0),
            ("Undef", Llsd::Undef, 0.0),
        ];
        for (label, value, expected) in cases {
            let actual = osd_f64(&value);
            if expected.is_nan() {
                assert!(actual.is_nan(), "{label}");
            } else {
                assert_eq!(actual, expected, "{label}");
            }
        }
    }

    /// The grammar behind [`parse_double_en_us`]: the fixture's
    /// `coerce int/real String:*` parses first, then the words the fixture
    /// measures, then the rejects — including the two non-ASCII digit
    /// families and the words `inf` and the `infinity` forms, which do not
    /// parse under the override's styles. The rejects and some parses
    /// extend the same grammar past the fixture's set (a grammar probe
    /// measured under the same styles; not committed).
    #[test]
    fn the_string_parse_table_matches_try_parse() {
        let parses: Vec<(&str, f64)> = vec![
            ("5.9", 5.9),
            ("-3.2", -3.2),
            ("1e2", 100.0),
            (" 5 ", 5.0),
            ("1,000", 1000.0),
            ("1,00", 100.0),
            ("1,000,", 1000.0),
            ("1,,00", 100.0),
            ("5.", 5.0),
            (".5", 0.5),
            ("+5", 5.0),
            ("1E2", 100.0),
            ("1,000.5", 1000.5),
            ("1,000,000.25", 1000000.25),
            ("1e-2", 0.01),
            ("  +1,234.50  ", 1234.5),
            ("0.0", 0.0),
            ("2.5", 2.5),
            ("3.5", 3.5),
            // The trim is the .NET parser's white set, U+0009 through U+000D
            // and U+0020: a tab, a newline, a vertical tab and a form feed
            // all go (the fixture's `coerce * String:<vtab>5` and `<ff>5`
            // rows measure the coercion path's view of the two the table
            // above does not carry).
            ("\t7", 7.0),
            ("7\n", 7.0),
            ("\u{b}7", 7.0),
            ("\u{c}7", 7.0),
        ];
        for (text, expected) in parses {
            assert_eq!(parse_double_en_us(text), Some(expected), "{text:?}");
        }
        // The `nan` word, any case and sign, parses to NaN; the `infinity`
        // words do not parse under these styles, where .NET's default
        // styles would take them (the fixture answers 0 for every form). The
        // symbol retry measures on the Unicode trim: the padded words parse,
        // the sign must sit beside the symbol, the en-US infinity symbol
        // U+221E parses signed, and neither symbol concatenates (the
        // fixture's `coerce real String` rows for all of them).
        assert!(parse_double_en_us("NaN").is_some_and(|value| value.is_nan()));
        assert!(parse_double_en_us("-NaN").is_some_and(|value| value.is_nan()));
        assert!(parse_double_en_us("nan").is_some_and(|value| value.is_nan()));
        assert_eq!(parse_double_en_us("Infinity"), None);
        assert_eq!(parse_double_en_us("infinity"), None);
        assert_eq!(parse_double_en_us("iNfInItY"), None);
        assert_eq!(parse_double_en_us("-Infinity"), None);
        assert_eq!(parse_double_en_us("1e400"), Some(f64::INFINITY));
        assert_eq!(parse_double_en_us("-0"), Some(-0.0));
        assert!(parse_double_en_us("\u{A0}NaN").is_some_and(|value| value.is_nan()));
        assert!(parse_double_en_us("NaN\u{3000}").is_some_and(|value| value.is_nan()));
        assert!(parse_double_en_us("\u{A0}-nan").is_some_and(|value| value.is_nan()));
        assert_eq!(parse_double_en_us("-\u{A0}nan"), None);
        assert_eq!(parse_double_en_us("NaN-"), None);
        assert_eq!(parse_double_en_us("\u{221E}"), Some(f64::INFINITY));
        assert_eq!(parse_double_en_us("-\u{221E}"), Some(f64::NEG_INFINITY));
        assert_eq!(parse_double_en_us("+\u{221E}"), Some(f64::INFINITY));
        assert_eq!(parse_double_en_us("\u{A0}\u{221E}"), Some(f64::INFINITY));
        assert_eq!(parse_double_en_us("\u{221E}\u{221E}"), None);
        // The fullwidth `nan` matches nothing: the case fold is ASCII.
        assert_eq!(parse_double_en_us("\u{FF4E}\u{FF41}\u{FF4E}"), None);
        let rejects = [
            "abc",
            "",
            ",100",
            "0x10",
            "0x1p3",
            "1e",
            "1e+",
            ".",
            "1_000",
            "TRUE",
            "5 5",
            "d5",
            "5d",
            "  ",
            "1.000,5",
            "1,000.5,",
            ".,",
            // "inf" is not a word .NET's TryParse accepts, in any case or
            // sign, although Rust's own parser would.
            "inf",
            "INF",
            "+inf",
            "-inf",
            "e5",
            "5e",
            "--5",
            "++5",
            "1.2e3.4",
            // The two non-ASCII digit families: ASCII digits only. The
            // fixture's `unicode` rows record the pin answering 0 (the
            // failed parse) for `١٢٣` and the (260) conversions throwing
            // `EX:FormatException` for `１２`.
            "\u{661}\u{662}\u{663}",
            "\u{FF11}\u{FF12}",
            // The white outside the parser's set: a leading or trailing
            // U+0085, U+00A0, U+2003 or U+3000 fails every one of the three
            // parsers — the fixture's `coerce int/real String:<nel>5`,
            // `<emsp>5`, `<nbsp>5`, `5<nbsp>` and `<ideo>5` rows answer 0,
            // so the cap's `agent_limit` "\u{A0}5" clamps to the capacity.
            // `str::trim` would have taken all four. The symbol retry does
            // not change these: a digit run is not a symbol word, so the
            // Unicode trim finds nothing to match.
            "\u{85}5",
            "\u{A0}5",
            "5\u{A0}",
            "\u{2003}5",
            "\u{3000}5",
            // The trailing sign: `NumberStyles.Float` carries no
            // `AllowTrailingSign`, so the cap's coercion refuses what the
            // decimal parse takes (the fixture's `coerce * String:5-`).
            "5-",
            "1.5-",
            " 5- ",
        ];
        for text in rejects {
            assert_eq!(parse_double_en_us(text), None, "{text:?}");
        }
    }

    /// The Date form through `(int)(uint)TotalSeconds`, against the
    /// fixture's `coerce int Date:*` rows: .NET 10 clamps a negative double
    /// to 0, saturates past `uint::MAX` to it, and the `(int)` of that
    /// wraps — which is Rust's saturating `as u32` followed by a wrapping
    /// `as i32`, value for value. The rows beyond the fixture's set follow
    /// the same saturations.
    #[test]
    fn the_date_integer_follows_the_fixture() {
        let cases: Vec<(&str, i64, i32)> = vec![
            // The fixture's anchor: 1970-01-02 is 86400 seconds.
            ("1970-01-02", 864_000_000_000, 86400),
            ("epoch", 0, 0),
            ("half a second truncates", 5_000_000, 0),
            // Pre-epoch clamps to 0 rather than wrapping negative.
            ("pre-epoch", -864_000_000_000, 0),
            ("far pre-epoch", -1_000_000_000_000_000_000, 0),
            // 2^31-1 seconds still fits the signed int after the wrap. The
            // tick count is the seconds over ten million.
            ("2^31-1 seconds", 21_474_836_470_000_000, i32::MAX),
            // 2^31 seconds wraps to the negative bound through the (int).
            ("2^31 seconds", 21_474_836_480_000_000, i32::MIN),
            // Past uint::MAX the (uint) saturates to it, and the (int) wraps
            // it to -1.
            ("uint::MAX seconds", 42_949_672_950_000_000, -1),
            ("one past", 42_949_672_960_000_000, -1),
            ("a huge date", 9_000_000_000_000_000_000, -1),
        ];
        for (label, ticks, expected) in cases {
            assert_eq!(osd_i32(&Llsd::Date(ticks)), Ok(expected), "{label}");
        }
    }

    /// The pin's 15-byte header sniff (OSDParser.Deserialize), including the
    /// two forms that fall to the JSON branch Ferroan does not parse.
    #[test]
    fn the_sniff_picks_the_parser_like_the_pin() {
        let mut map = Map::new();
        map.insert("a".to_owned(), Llsd::Integer(1));
        map.insert("b".to_owned(), Llsd::Integer(2));
        map.insert("c".to_owned(), Llsd::Integer(3));
        let value = Llsd::Map(map);

        // "<llsd>" and the XML declaration are the XML forms.
        assert!(matches!(parse_body(&to_xml(&value)), Some(Llsd::Map(_))));
        let mut declared = b"<?xml version=\"1.0\"?>\n".to_vec();
        declared.extend_from_slice(&to_xml(&value));
        assert!(
            matches!(parse_body(&declared), Some(Llsd::Map(_))),
            "the XML declaration routes to the XML parser"
        );

        // The notation and binary headers, spaced exactly as the pin's sniff
        // compares them. The notation framing without the newline
        // is the pin's own serializer's (fixtures/region-write's
        // "sniff-header notation-framed" line: `<? llsd/notation ?>{'a':`),
        // and both forms parse as the pin's sniff parses them.
        let mut notation = b"<? llsd/notation ?>\n".to_vec();
        notation.extend_from_slice(to_notation(&value).as_bytes());
        assert!(matches!(parse_body(&notation), Some(Llsd::Map(_))));
        let notation = to_notation(&value);
        let mut pinned = b"<? llsd/notation ?>".to_vec();
        pinned.extend_from_slice(notation.as_bytes());
        assert!(
            matches!(parse_body(&pinned), Some(Llsd::Map(_))),
            "the pin's own notation framing parses"
        );
        let mut binary = b"<? llsd/binary ?>\n".to_vec();
        binary.extend_from_slice(&to_binary(&value));
        assert!(matches!(parse_body(&binary), Some(Llsd::Map(_))));

        // The spaced llsd/xml prologue: the pin's XML reader refuses the
        // malformed processing instruction, its catch-all answers
        // `new OSD()` (Unknown, fixtures/region-write's
        // "sniff llsd-xml-prolog" line), and the handler's cast to OSDMap
        // answers 400. A body behind that prologue is never parsed by the
        // pin, so ferroan answers the same 400.
        let mut prolog = b"<? llsd/xml?>\n".to_vec();
        prolog.extend_from_slice(&to_xml(&value));
        assert_eq!(
            parse_body(&prolog),
            None,
            "the pin's xml prologue answers Unknown, which the cast refuses"
        );

        // The unspaced binary header does not match the pin's own spaced
        // sniff and falls to the JSON branch: 400 here, as the pin's LitJson
        // exception answers 400. (ferroan_llsd accepts both header forms;
        // only the spaced one reaches it, which is the pin's behavior.)
        let mut unspaced = b"<?llsd/binary?>\n".to_vec();
        unspaced.extend_from_slice(&to_binary(&value));
        assert_eq!(parse_body(&unspaced), None);

        // JSON, garbage, a short body, the wrong case and empty are all the
        // 400: the ordinal comparison is case-sensitive, and a body shorter
        // than the header fails every test.
        assert_eq!(parse_body(b"{\"a\": 1}"), None);
        assert_eq!(parse_body(b"not llsd at all"), None);
        assert_eq!(parse_body(b"<lls"), None);
        assert_eq!(parse_body(b"<LLSD><map></map></LLSD>"), None);
        assert_eq!(parse_body(b""), None);
    }

    /// `SetRegionInfobyCap` (571-631) on a full map: every key lands, in the
    /// source's order, with the clamp and the bucket applied. The fixture's
    /// `cap full` row records the same walk.
    #[test]
    fn the_cap_write_keeps_the_pins_key_order() {
        let map = map_of(&[
            ("block_terraform", Llsd::Boolean(true)),
            ("block_fly", Llsd::Boolean(true)),
            ("allow_damage", Llsd::Boolean(true)),
            ("allow_land_resell", Llsd::Boolean(false)),
            ("agent_limit", Llsd::Integer(40)),
            ("prim_bonus", Llsd::Real(1.5)),
            ("sim_access", Llsd::Integer(20)),
            ("restrict_pushobject", Llsd::Boolean(true)),
            ("allow_parcel_changes", Llsd::Boolean(true)),
            ("block_parcel_search", Llsd::Boolean(true)),
        ]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(!outcome.threw);
        assert_eq!(
            outcome.write,
            RegionInfoWrite {
                block_terraform: Some(true),
                block_fly: Some(true),
                allow_damage: Some(true),
                // The cap key stores directly (592-593); the negation
                // belongs to the (260) path alone.
                allow_land_resell: Some(false),
                restrict_pushing: Some(true),
                allow_land_join_divide: Some(true),
                block_show_in_search: Some(true),
                // 40 is above 1 and at most the capacity: kept (598-601).
                agent_limit: Some(40),
                object_bonus: Some(1.5),
                // 20 is at most 21: bucket 1 (610-617).
                maturity: Some(1),
            }
        );
        // An empty map assigns nothing. The handler's Count < 3 refuses the
        // body before this runs; the walk itself is key-driven.
        let outcome = set_region_info_by_cap(&Map::new(), CAPACITY);
        assert_eq!(outcome.write, RegionInfoWrite::default());
        assert!(!outcome.threw);
    }

    /// The clamp and bucket tables against the fixture's `cap
    /// clamp-agent_limit-*` and `cap bucket-sim_access-*` rows (the world's
    /// capacity is 100), plus the capacity's own effect: the clamp ranks
    /// against `RegionInfo.AgentCapacity`, not the settings' current limit.
    #[test]
    fn the_clamp_and_bucket_tables_match_the_fixture() {
        let limits: Vec<(i32, i32)> = vec![
            (i32::MIN, CAPACITY),
            (-5, CAPACITY),
            (0, CAPACITY),
            (1, CAPACITY),
            (2, 2),
            (40, 40),
            (CAPACITY, CAPACITY),
            (CAPACITY + 1, CAPACITY),
            (i32::MAX, CAPACITY),
        ];
        for (sent, expected) in limits {
            let map = map_of(&[("agent_limit", Llsd::Integer(sent))]);
            assert_eq!(
                set_region_info_by_cap(&map, CAPACITY).write.agent_limit,
                Some(expected),
                "agent_limit {sent}"
            );
        }
        let levels: Vec<(i32, i32)> = vec![
            (i32::MIN, 0),
            (-1, 0),
            (0, 0),
            (13, 0),
            (14, 1),
            (21, 1),
            (22, 2),
            (100, 2),
            (i32::MAX, 2),
        ];
        for (sent, expected) in levels {
            let map = map_of(&[("sim_access", Llsd::Integer(sent))]);
            assert_eq!(
                set_region_info_by_cap(&map, CAPACITY).write.maturity,
                Some(expected),
                "sim_access {sent}"
            );
        }
        let map = map_of(&[("agent_limit", Llsd::Integer(50))]);
        assert_eq!(
            set_region_info_by_cap(&map, 250).write.agent_limit,
            Some(50)
        );
        let map = map_of(&[("agent_limit", Llsd::Integer(251))]);
        assert_eq!(
            set_region_info_by_cap(&map, 250).write.agent_limit,
            Some(250)
        );
    }

    /// The symbol words through the real cap walk, against the fixture's
    /// `cap walk-prim_bonus-string-nbsp-NaN`,
    /// `cap walk-sim_access-string-infinity` and
    /// `cap walk-prim_bonus-string-infinity` rows: the review's failing
    /// case (a U+00A0-padded NaN bonus the pin stores as NaN, where a
    /// grammar-only parse stored 0) and the follow-up's infinity symbol
    /// (the saturating level buckets to maturity 2, the bonus stores
    /// Infinity).
    #[test]
    fn the_symbol_words_land_through_the_walk() {
        let map = map_of(&[("prim_bonus", Llsd::String("\u{A0}NaN".to_owned()))]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(!outcome.threw);
        assert!(
            outcome
                .write
                .object_bonus
                .is_some_and(|value| value.is_nan()),
            "the padded NaN stores as the pin's NaN bonus"
        );

        let map = map_of(&[("sim_access", Llsd::String("\u{221E}".to_owned()))]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(!outcome.threw);
        assert_eq!(
            outcome.write.maturity,
            Some(2),
            "the saturating level buckets past 21"
        );

        let map = map_of(&[("prim_bonus", Llsd::String("\u{221E}".to_owned()))]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(!outcome.threw);
        assert_eq!(
            outcome.write.object_bonus,
            Some(f64::INFINITY),
            "the infinity symbol stores as the pin's Infinity bonus"
        );
    }

    /// A coercion that throws stops the key walk where the pin's exception
    /// escapes: the keys before the throw stay assigned, the keys after are
    /// never reached, and the job moves the model only (597, 609). The
    /// fixture's `cap partial-throw`, `cap throw-*` and
    /// `cap order-prim_bonus-before-sim_access-throw` rows record the same
    /// stops and the walk's order between the two throwing keys, snapshot
    /// by snapshot.
    #[test]
    fn a_throwing_binary_stops_the_later_keys() {
        let map = map_of(&[
            ("block_terraform", Llsd::Boolean(true)),
            ("agent_limit", Llsd::Binary(vec![1, 2])),
            ("prim_bonus", Llsd::Real(2.0)),
            ("sim_access", Llsd::Integer(20)),
            ("restrict_pushobject", Llsd::Boolean(true)),
        ]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(outcome.threw);
        assert_eq!(
            outcome.write.block_terraform,
            Some(true),
            "the key before the throw stays assigned"
        );
        assert_eq!(
            outcome.write.agent_limit, None,
            "the throwing key assigns nothing"
        );
        assert_eq!(
            outcome.write.object_bonus, None,
            "the keys after the throw are never reached"
        );
        assert_eq!(outcome.write.maturity, None);
        assert_eq!(outcome.write.restrict_pushing, None);

        // The same throw from the second coercing key stops only what
        // follows it.
        let map = map_of(&[
            ("agent_limit", Llsd::Integer(40)),
            ("sim_access", Llsd::Binary(vec![1, 2, 3])),
            ("restrict_pushobject", Llsd::Boolean(true)),
        ]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(outcome.threw);
        assert_eq!(outcome.write.agent_limit, Some(40));
        assert_eq!(outcome.write.maturity, None);
        assert_eq!(outcome.write.restrict_pushing, None);

        // The fixture's order row
        // (`cap order-prim_bonus-before-sim_access-throw`): prim_bonus is
        // the 6th key and is assigned before sim_access, the 7th, throws;
        // restrict_pushobject, the 8th, is never reached. A walk that
        // ordered the two throwing keys the other way would leave the
        // bonus at its fresh value, which the pin's row rules out
        // (`object_bonus=2` beside the fresh `maturity=0`).
        let map = map_of(&[
            ("prim_bonus", Llsd::Real(2.0)),
            ("sim_access", Llsd::Binary(vec![1, 2, 3])),
            ("restrict_pushobject", Llsd::Boolean(true)),
        ]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(outcome.threw);
        assert_eq!(
            outcome.write.object_bonus,
            Some(2.0),
            "the key before the throw stays assigned"
        );
        assert_eq!(outcome.write.maturity, None);
        assert_eq!(outcome.write.restrict_pushing, None);

        // Four bytes do not throw: the big-endian word lands, and the clamp
        // takes it past the capacity (598-601).
        let map = map_of(&[("agent_limit", Llsd::Binary(vec![0, 1, 0, 0]))]);
        let outcome = set_region_info_by_cap(&map, CAPACITY);
        assert!(!outcome.threw);
        assert_eq!(outcome.write.agent_limit, Some(CAPACITY));
    }

    /// `EstateSetRegionInfoHandler` (540-568) on the nine converted
    /// parameters: every assigned field is `Some`, the double negation of
    /// `blockLandResell` cancels, the clamp and the bucket apply, and
    /// `block_show_in_search` — which the handler never assigns — stays
    /// `None`. The fixture's `handler *` rows record the same assignments,
    /// including the float widening at `object_bonus_0.1`.
    #[test]
    fn write_from_message_maps_the_nine() {
        let message = SetRegionInfoMessage {
            block_terraform: true,
            no_fly: false,
            allow_damage: true,
            // 11034's `!` applied; the handler negates it again at 546.
            block_land_resell: false,
            max_agents: 100,
            object_bonus_factor: 1.5,
            mature_level: 20,
            restrict_push_object: true,
            allow_parcel_changes: false,
        };
        assert_eq!(
            write_from_message(&message, CAPACITY),
            RegionInfoWrite {
                block_terraform: Some(true),
                block_fly: Some(false),
                allow_damage: Some(true),
                // The two negations cancel: the stored value is the
                // parameter's own conversion inverted once (546, 11034).
                allow_land_resell: Some(true),
                restrict_pushing: Some(true),
                allow_land_join_divide: Some(false),
                block_show_in_search: None,
                // 100 is above 1 and at most the capacity: kept (551-554).
                agent_limit: Some(100),
                // The handler's float widens to the double (556); the
                // narrowing happened at LLClientView.cs 11036.
                object_bonus: Some(1.5),
                // 20 is at most 21: bucket 1 (558-563).
                maturity: Some(1),
            }
        );
        // The clamp's edges: 1 is not above 1, and 101 is past the capacity,
        // so both take the capacity.
        let over = SetRegionInfoMessage {
            max_agents: 101,
            ..message.clone()
        };
        assert_eq!(
            write_from_message(&over, CAPACITY).agent_limit,
            Some(CAPACITY)
        );
        let under = SetRegionInfoMessage {
            max_agents: 1,
            ..message.clone()
        };
        assert_eq!(
            write_from_message(&under, CAPACITY).agent_limit,
            Some(CAPACITY)
        );
        // The bucket's edges.
        let bucketed = [
            (13_i16, 0),
            (14, 1),
            (21, 1),
            (22, 2),
            (i16::MIN, 0),
            (i16::MAX, 2),
        ];
        for (level, expected) in bucketed {
            let message = SetRegionInfoMessage {
                mature_level: level,
                ..message.clone()
            };
            assert_eq!(
                write_from_message(&message, CAPACITY).maturity,
                Some(expected)
            );
        }
    }

    /// The handler's status table on a frameless region: the 404, the three
    /// 400s, the miss, and the 501 the pin's no-estate-module answer maps to
    /// (36-40) — which comes after the 400s and stands in for the presence
    /// check, because a frameless region has no scene to look one up in.
    #[tokio::test]
    async fn the_handler_answers_the_status_table() {
        let (jobs, _inbox) = mpsc::channel(1);
        let caps = RegionInfoWriteCaps::new(None, CAPACITY, jobs, gate_for(Uuid::nil()));

        // A method other than POST is the handler's 404 (91-95).
        let answer = caps.handle(exchange("GET", body(&three_keys()))).await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        assert!(answer.body.is_empty(), "the pin's answers carry no body");

        // A body that does not parse is the 400 (99-105).
        let answer = caps
            .handle(exchange("POST", b"not llsd at all".to_vec()))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // A body that is not a map is the 400 (106).
        let answer = caps
            .handle(exchange(
                "POST",
                to_xml(&Llsd::Array(vec![Llsd::Integer(1)])),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // Fewer than three keys is the 400 (24).
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[("a", Llsd::Integer(1)), ("b", Llsd::Integer(2))]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // Three keys and no frame is the 501 (36-40).
        let answer = caps.handle(exchange("POST", body(&three_keys()))).await;
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);

        // Another cap's name is a miss, left to the next service in the
        // composition chain.
        let mut other = exchange("POST", body(&three_keys()));
        other.name = "FetchInventory2".to_owned();
        assert!(!caps.handle(other).await.handled);
    }

    /// The present estate owner writes and gets the 200; an agent who is not
    /// in the scene, and one who is but may not issue estate commands, are
    /// both the 401 of DispatchRegionInfo 30.
    #[tokio::test]
    async fn the_present_owner_writes_and_the_rest_is_unauthorized() {
        let rig = rig(None).await;

        let answer = rig.caps.handle(exchange("POST", body(&three_keys()))).await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        assert!(answer.body.is_empty());

        // An agent who is not in the scene: the presence half of 30.
        let ghost = Uuid::from_u128(78);
        let answer = rig
            .caps
            .handle(exchange_for(ghost, "POST", body(&three_keys())))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);

        // An agent who is present but neither the estate owner nor a
        // manager: the CanIssueEstateCommand half of 30.
        let stranger = Uuid::from_u128(77);
        rig.frame
            .post_login(stranger, presence(), stranger)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let answer = rig
            .caps
            .handle(exchange_for(stranger, "POST", body(&three_keys())))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        // And the owner's own write still goes through after both refusals.
        let answer = rig.caps.handle(exchange("POST", body(&three_keys()))).await;
        assert_eq!(answer.status, StatusCode::OK);
    }

    /// The gate unbound fails closed to the 501. main.rs binds it after the
    /// estate store loads and before the listener serves; a region that
    /// reached a cap request before that has a wiring bug, and the pin's
    /// handler always exists beside the module (docs/found/Q616.md).
    #[tokio::test]
    async fn the_unbound_gate_is_not_implemented() {
        let agent = Uuid::from_u128(AGENT);
        let frame = present_frame(agent).await;
        let (jobs, _inbox) = mpsc::channel(1);
        let caps = RegionInfoWriteCaps::new(
            Some(Arc::clone(&frame)),
            CAPACITY,
            jobs,
            Arc::new(OnceLock::new()),
        );
        let answer = caps.handle(exchange("POST", body(&three_keys()))).await;
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);
    }

    /// The write lands the stored row, the pin's `Save()` (628): the cap's
    /// 200 comes after the worker has stored, so the readback below sees the
    /// write. The map carries all ten keys of the walk, in the source's
    /// order, and every value is the opposite of the store's materialised
    /// default — so each of the model's ten fields the save carries onto the
    /// row (`RegionInfoSettings::apply_row`, region_info.rs) is
    /// load-bearing here, and the fixture's `cap full` and `handler` rows
    /// carry the walk's side of each key. The fixture store carries the
    /// settings writer's own region.
    #[tokio::test]
    async fn the_write_lands_the_row() {
        let (dir, connection) = scratch_store("cap-row");
        let rig = rig(Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }))
        .await;
        let map = map_of(&[
            ("block_terraform", Llsd::Boolean(true)),
            ("block_fly", Llsd::Boolean(true)),
            ("allow_damage", Llsd::Boolean(true)),
            ("allow_land_resell", Llsd::Boolean(false)),
            ("agent_limit", Llsd::Integer(77)),
            ("prim_bonus", Llsd::Real(2.5)),
            ("sim_access", Llsd::Integer(20)),
            ("restrict_pushobject", Llsd::Boolean(true)),
            ("allow_parcel_changes", Llsd::Boolean(false)),
            ("block_parcel_search", Llsd::Boolean(true)),
        ]);
        let answer = rig
            .caps
            .handle(exchange("POST", to_xml(&Llsd::Map(map))))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let source = open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        let SettingsSource::Row(Some(row)) = source else {
            panic!("the store has a row");
        };
        assert!(row.block_terraform);
        assert!(row.block_fly);
        assert!(row.allow_damage);
        assert!(!row.allow_land_resell);
        assert_eq!(row.agent_limit, 77);
        assert_eq!(row.object_bonus, 2.5);
        assert_eq!(row.maturity, 1);
        assert!(row.restrict_pushing);
        assert!(!row.allow_land_join_divide);
        assert!(row.block_show_in_search);
        drop(dir);
    }

    /// A store whose SQLite file was never created: the read answers
    /// `Row(None)`, the save is skipped — a row cannot be invented, and the
    /// pin's materialise-fresh-and-upsert stays a recorded alternative
    /// (docs/found/Q616.md) — and the write still answers and still fans
    /// out: the open viewer's queue holds the `RegionInfo` packet carrying
    /// the write's own value, which is the half the first port dropped when
    /// it returned before the fan-out.
    #[tokio::test]
    async fn the_write_answers_when_the_store_has_no_row() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-info-write-no-row");
        let path = dir.path().join("RegionStore.db");
        let connection = format!("URI=file:{};UseUTF16Encoding=True", path.display());
        let rig = rig(Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }))
        .await;
        // An open viewer to read the fan-out through: the pin's fan-out at
        // 631 runs unconditionally, and so does this one.
        let viewer = Uuid::from_u128(81);
        let feed = rig.frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Row".to_owned(),
                last_name: "Less".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        rig.frame
            .attach(viewer, link)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let map = map_of(&[
            ("block_terraform", Llsd::Boolean(true)),
            ("agent_limit", Llsd::Integer(77)),
            ("sim_access", Llsd::Integer(20)),
        ]);
        let answer = rig
            .caps
            .handle(exchange("POST", to_xml(&Llsd::Map(map))))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let source = open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        assert!(
            matches!(source, SettingsSource::Row(None)),
            "the skipped save invented no row"
        );
        assert!(!path.exists(), "and the store file was not created");
        // The answer resolves after the fan-out, so the packet is already
        // queued: one `RegionInfo` for the open viewer, carrying the write.
        let queued: Vec<ferroan_protocol::msgs::RegionInfo> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::RegionInfo(info) => Some(*info),
                _ => None,
            })
            .collect();
        assert_eq!(queued.len(), 1, "the row-less write still fanned out");
        assert_eq!(
            queued[0].agent_data.agent_id, viewer,
            "the open viewer's own id"
        );
        assert_eq!(
            queued[0].region_info.max_agents, 77,
            "the write's own value, applied to the model"
        );
        drop(dir);
    }

    /// One viewer with an open circuit and its feed (Q621): `is_open` is the
    /// only gate `send_region_handshake_to_all` applies, as
    /// `Scene.ForEachClient` (`Scene.cs` 5957-5960) has none but the circuit
    /// `LLClientView` needs before it is one.
    async fn open_viewer(
        frame: &Arc<TerrainFrame>,
        agent: Uuid,
    ) -> Arc<ferroan_scene::terse::ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Terrain".to_owned(),
                last_name: "Writer".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        feed
    }

    /// The `RegionHandshake` packets one feed holds, in queue order (Q621).
    fn handshakes(
        feed: &ferroan_scene::terse::ViewerFeed,
    ) -> Vec<ferroan_protocol::msgs::RegionHandshake> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::RegionHandshake(handshake) => Some(*handshake),
                _ => None,
            })
            .collect()
    }

    /// Wait until `collect` answers, polling. The (260) terrain path has no
    /// answer channel — the pin's packet queue drops a failed job with a log
    /// line (`JobEngine.cs` 246-250) and the connection lives — so a test waits
    /// on what the worker's last step leaves rather than on a reply, and a
    /// barrier posted from the test would race the worker's own first post.
    async fn wait_for<T>(mut collect: impl FnMut() -> Option<T>) -> T {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if let Some(value) = collect() {
                    return value;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the worker reached its fan-out")
    }

    /// How long a test waits for the frame's coarse gate to send.
    ///
    /// The gate runs every `COARSE_EVERY_FRAMES` frames, which at `FRAME_TIME`
    /// is a little over four seconds, and a viewer attached after a beat waits
    /// for the next one. The bound is on this repository's own frame loop and
    /// not on anything from outside, so it is generous rather than tight.
    const GATE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

    /// The frame loop's own count of finished frames, read from outside the
    /// crate.
    ///
    /// `tick` counts the frame first and then tests the count, and this is the
    /// count the last finished tick left behind. Two readings of it bound the
    /// beats that were due between them, so a test never has to know the host's
    /// clock or guess how long its own window was.
    async fn frames_of(frame: &TerrainFrame) -> u64 {
        frame.frames().unwrap().wait().await.unwrap()
    }

    /// How many of the frame's coarse beats fell in `(before, after]`.
    ///
    /// The gate runs inside `tick` on every `COARSE_EVERY_FRAMES`-th frame, so
    /// the beats due between two readings of the loop's count are the multiples
    /// of that period in the half-open interval above. Equal readings bound no
    /// beat. The count starts at one, never at zero, so the first beat is
    /// counted against a window that follows it and not one that precedes it.
    ///
    /// The period is the scene crate's own constant rather than a number
    /// written here, and the check below treats that count as an upper bound
    /// not an equality: the count says what the gate can have put on the feed,
    /// never what it must have. Taking the period from the constant is what
    /// keeps that bound true if the gate's cadence ever moved, because the
    /// bound moves with it; a number written here would go stale in whichever
    /// direction the move left it, a stale-high bound quietly widening what the
    /// window authorizes and a stale-low one reddening on the host's schedule
    /// instead of counting the beats the gate actually sends.
    fn coarse_beats_due(before: u64, after: u64) -> u64 {
        if after <= before {
            return 0;
        }
        ((before + 1)..=after)
            .filter(|frame| frame.is_multiple_of(ferroan_scene::COARSE_EVERY_FRAMES))
            .count() as u64
    }

    /// Everything on `feed` up to and including the frame's coarse gate's next
    /// packet, taken off the feed.
    ///
    /// `SendCoarseLocations` runs on the frame thread every
    /// `COARSE_EVERY_FRAMES` frames and goes to every viewer whose circuit is
    /// open. Waiting for one of its packets is what proves the feed carries the
    /// gate at all, so that the count a test takes off the same feed afterwards
    /// is a measurement and not a channel nothing reaches.
    async fn take_through_a_gate_packet(
        feed: &ferroan_scene::terse::ViewerFeed,
    ) -> Vec<AvatarPacket> {
        tokio::time::timeout(GATE_WAIT, async {
            loop {
                let pushed: Vec<AvatarPacket> = feed.take_avatar_packets(usize::MAX);
                if pushed
                    .iter()
                    .any(|packet| matches!(packet, AvatarPacket::Coarse(_)))
                {
                    break pushed;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the frame's coarse gate never sent")
    }

    /// The coarse packets among `pushed`, in queue order.
    fn coarse_among(pushed: &[AvatarPacket]) -> Vec<&ferroan_scene::CoarseLocations> {
        pushed
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::Coarse(locations) => Some(locations),
                _ => None,
            })
            .collect()
    }

    /// A (260) terrain packet end to end through the worker (Q621): the blocks
    /// land on the frame's live terrain, `Save()` (681, 710) puts them on the
    /// stored row, and every open viewer is offered a `RegionHandshake`
    /// carrying the post-write state — once per block that assigned, in the
    /// packet's order, because the pin's `foreach` (11059, 11077) fires one
    /// event per block and each event runs the three tail steps. Two viewers,
    /// because `sendRegionHandshakeToAll` (205-208) is a walk and one viewer
    /// would not tell a walk from a single send.
    ///
    /// The first packet is a PBR viewer's: four `texturedetail` blocks, two of
    /// which the pin refuses — corner 9 is its `default: return;` (656-657,
    /// 676-677) and the zero UUID is the refusal at 637-638 — so two save and
    /// two fan out. The second is three `textureheights` blocks, corner 7
    /// refused (706-707), one of them past both elevation constants, which the
    /// property clamps (−250 to −100 and 9e6 to 4000).
    ///
    /// The builder is a stand-in for the region's `terrain_handshake_for`: it
    /// marks the packet with the three values the assertions read, which is the
    /// seam `main.rs` installs and the only part of it a scene test can reach.
    #[tokio::test]
    async fn a_terrain_packet_moves_the_row_and_resends_the_handshake() {
        let (dir, connection) = scratch_store("terrain-row");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let feed_one = open_viewer(&frame, Uuid::from_u128(121)).await;
        let feed_two = open_viewer(&frame, Uuid::from_u128(122)).await;

        // The row as the region loaded it, installed as the live terrain.
        let SettingsSource::Row(Some(row)) =
            open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                .await
                .unwrap()
        else {
            panic!("the fixture store carries a row");
        };
        let before = *row;
        frame
            .set_terrain_settings(TerrainSettings::from_stored(&before))
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .set_handshake_builder(Arc::new(|_agent: Uuid, settings: &TerrainSettings| {
                let mut packet = ferroan_protocol::msgs::RegionHandshake::default();
                packet.region_info.terrain_detail0 = settings.pbr[0];
                packet.region_info.terrain_start_height00 = settings.start_heights[0] as f32;
                packet.region_info.terrain_height_range11 = settings.height_ranges[3] as f32;
                packet
            }))
            .unwrap()
            .wait()
            .await
            .unwrap();

        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            Some(store),
            stored_region(),
            None,
        );

        let corner_zero = Uuid::from_u128(0x6210);
        let corner_two = Uuid::from_u128(0x6212);
        jobs.try_send(RegionWriteJob::Terrain(TerrainWriteJob {
            writes: terrain_texture_writes(
                &[
                    TerrainTextureMessage {
                        corner: 0,
                        texture: corner_zero,
                    },
                    TerrainTextureMessage {
                        corner: 9,
                        texture: Uuid::from_u128(0x6211),
                    },
                    TerrainTextureMessage {
                        corner: 2,
                        texture: corner_two,
                    },
                    TerrainTextureMessage {
                        corner: 1,
                        texture: Uuid::nil(),
                    },
                ],
                true,
            ),
        }))
        .unwrap();
        jobs.try_send(RegionWriteJob::Terrain(TerrainWriteJob {
            writes: terrain_height_writes(&[
                TerrainHeightsMessage {
                    corner: 0,
                    low: 11.5,
                    high: 61.25,
                },
                TerrainHeightsMessage {
                    corner: 7,
                    low: 1.0,
                    high: 2.0,
                },
                TerrainHeightsMessage {
                    corner: 3,
                    low: -250.0,
                    high: 9_000_000.0,
                },
            ]),
        }))
        .unwrap();

        let mut seen_one = Vec::new();
        let mut seen_two = Vec::new();
        wait_for(|| {
            seen_one.extend(handshakes(&feed_one));
            seen_two.extend(handshakes(&feed_two));
            (seen_one.len() == 4 && seen_two.len() == 4).then_some(())
        })
        .await;

        // Two per packet: the refused blocks stored and fanned out nothing.
        for seen in [&seen_one, &seen_two] {
            assert_eq!(seen.len(), 4, "one handshake per assigning block");
            assert!(
                seen.iter()
                    .all(|packet| packet.region_info.terrain_detail0 == corner_zero),
                "every packet carries the post-write PBR corner"
            );
        }
        assert_eq!(
            seen_one[0].region_info.terrain_start_height00, before.terrain_start_heights[0] as f32,
            "the first packet's handshakes carry the loaded elevation"
        );
        assert_eq!(
            seen_one[3].region_info.terrain_start_height00, 11.5,
            "the second packet's first assigning block wrote corner 0"
        );
        assert_eq!(
            seen_one[2].region_info.terrain_height_range11, before.terrain_height_ranges[3] as f32,
            "corner 3 has not been written yet"
        );
        assert_eq!(
            seen_one[3].region_info.terrain_height_range11, 4000.0,
            "the last block's 9e6 clamped to Constants.MaxTerrainHeightmap"
        );

        // `Save()` (681, 710) put all of it on the row.
        let SettingsSource::Row(Some(row)) =
            open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                .await
                .unwrap()
        else {
            panic!("the store still carries a row");
        };
        assert_eq!(row.terrain_pbr[0], corner_zero);
        assert_eq!(row.terrain_pbr[2], corner_two);
        assert_eq!(
            row.terrain_pbr[1], before.terrain_pbr[1],
            "corner 1 refused"
        );
        assert_eq!(row.terrain_pbr[3], before.terrain_pbr[3]);
        assert_eq!(
            row.terrain_textures, before.terrain_textures,
            "a PBR viewer's write leaves the classic set alone"
        );
        assert_eq!(row.terrain_start_heights[0], 11.5);
        assert_eq!(
            row.terrain_start_heights[3], -100.0,
            "−250 clamped to Constants.MinTerrainHeightmap"
        );
        assert_eq!(
            row.terrain_start_heights[1],
            before.terrain_start_heights[1]
        );
        assert_eq!(
            row.terrain_start_heights[2],
            before.terrain_start_heights[2]
        );
        assert_eq!(row.terrain_height_ranges[0], 61.25);
        assert_eq!(row.terrain_height_ranges[3], 4000.0);
        assert_eq!(
            row.terrain_height_ranges[1],
            before.terrain_height_ranges[1]
        );
        drop(dir);
    }

    /// Three estate console commands end to end through the worker (Q727): each
    /// one moves the frame's live model, `Save()` (122, 160, 183, 238) puts it on
    /// the stored row, and `sendRegionHandshakeToAll()` (124, 162, 185, 240)
    /// offers every open viewer a `RegionHandshake` carrying the post-write
    /// terrain. Two viewers, because that tail is a walk over
    /// `Scene.ForEachClient` (`EstateManagementModule.cs` 205-208) and one viewer
    /// would not tell a walk from a single send.
    ///
    /// One handshake per **command** and not per corner: the second job is corner
    /// −1, which assigns all four corners (210-219) and still runs the tail once.
    /// That is the console's own difference from the two (260) terrain methods,
    /// whose `foreach` fires one event per block and so one handshake per block —
    /// and the reason a corner count cannot be read off the fan-out here.
    ///
    /// The third job is the water command, and it is the row's water claim read
    /// off the store: 181 assigns `WaterHeight` and nothing clamps it to the
    /// viewer panel's 100 m, so 250 is stored as 250 and the property's own 0 to
    /// 8000 is the only bound (`RegionSettings.cs` 225-254's water setter). The
    /// packet it resends carries the terrain it did not move, which is the
    /// comment on [`write_console_job`]'s fan-out.
    ///
    /// The fourth job is a terrain setter on purpose, and it is the one that
    /// makes the row read at the end a claim about more than 181. Its save is
    /// the read-modify-write [`save_settings_row`] runs over the row it opened,
    /// and it runs **after** the water command's, so the stored water height has
    /// to still be 250 when the test reads it: the pin's `Save()` (122, 160,
    /// 183, 238) persists the whole `RegionSettings` object, and a terrain
    /// command that wrote a row of its own would take the water column with it.
    /// With the three jobs this test carried before, no assertion could see that
    /// — the water command ran last and wrote 250 over whatever the two terrain
    /// saves left.
    ///
    /// What this test does not do is prove the save runs before the fan-out. Both
    /// steps happening is; their order is the code's and is cited to 122 and 124,
    /// and swapping the two leaves this test green — measured, with the fan-out
    /// moved above the save `cargo test -p ferroan-region --locked` still answered
    /// 974 passed and 0 failed.
    /// [`a_console_write_whose_save_fails_fans_out_nothing`] is the test that
    /// proves it, by failing the save and asserting the fan-out never ran; the
    /// reverse order the (260) water path takes (753 then 754) is what
    /// [`a_water_packet_moves_the_row_and_fans_out_without_a_handshake`] proves by
    /// reading the row as the barrier for the fan-out.
    #[tokio::test]
    async fn a_console_command_moves_the_row_and_resends_the_handshake() {
        let (dir, connection) = scratch_store("console-row");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let feed_one = open_viewer(&frame, Uuid::from_u128(7271)).await;
        let feed_two = open_viewer(&frame, Uuid::from_u128(7272)).await;

        // The row as the region loaded it, installed as the live terrain and as
        // the live water model, which is what the region's startup does.
        let SettingsSource::Row(Some(row)) =
            open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                .await
                .unwrap()
        else {
            panic!("the fixture store carries a row");
        };
        let before = *row;
        frame
            .set_terrain_settings(TerrainSettings::from_stored(&before))
            .unwrap()
            .wait()
            .await
            .unwrap();
        let mut model = ferroan_scene::RegionInfoModel::default();
        model.settings.water_height = before.water_height;
        model.settings.terrain_raise_limit = before.terrain_raise_limit;
        model.settings.terrain_lower_limit = before.terrain_lower_limit;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        // A stand-in for the region's builder, so an empty feed is the walk
        // having run and sent nothing and not the no-builder case.
        frame
            .set_handshake_builder(Arc::new(|_agent: Uuid, settings: &TerrainSettings| {
                let mut packet = ferroan_protocol::msgs::RegionHandshake::default();
                packet.region_info.terrain_detail0 = settings.pbr[0];
                packet.region_info.terrain_start_height00 = settings.start_heights[0] as f32;
                packet
            }))
            .unwrap()
            .wait()
            .await
            .unwrap();

        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            Some(store),
            stored_region(),
            None,
        );

        let corner_zero = Uuid::from_u128(0x7270);
        jobs.try_send(RegionWriteJob::Console(
            ferroan_scene::ConsoleWrite::Texture {
                corner: 0,
                texture: corner_zero,
                pbr: true,
            },
        ))
        .unwrap();
        jobs.try_send(RegionWriteJob::Console(
            ferroan_scene::ConsoleWrite::Heights {
                corner: ferroan_scene::ALL_CORNERS,
                low: 2.0,
                high: 30.0,
            },
        ))
        .unwrap();
        jobs.try_send(RegionWriteJob::Console(
            ferroan_scene::ConsoleWrite::Water { height: 250.0 },
        ))
        .unwrap();
        // The fourth command: the same terrain setter as the second, queued
        // after the water command so that its save — the read-modify-write over
        // the stored row — runs with the water column already at 250.
        jobs.try_send(RegionWriteJob::Console(
            ferroan_scene::ConsoleWrite::Heights {
                corner: ferroan_scene::ALL_CORNERS,
                low: 2.0,
                high: 30.0,
            },
        ))
        .unwrap();

        let mut seen_one = Vec::new();
        let mut seen_two = Vec::new();
        wait_for(|| {
            seen_one.extend(handshakes(&feed_one));
            seen_two.extend(handshakes(&feed_two));
            (seen_one.len() == 4 && seen_two.len() == 4).then_some(())
        })
        .await;

        // One per command per viewer, in the queue's order, each carrying the
        // terrain that command left behind.
        for seen in [&seen_one, &seen_two] {
            assert_eq!(seen.len(), 4, "one handshake per command, not per corner");
            assert_eq!(
                seen[0].region_info.terrain_detail0, corner_zero,
                "the texture command's own resend carries it"
            );
            assert_eq!(
                seen[1].region_info.terrain_start_height00, 2.0,
                "corner -1 wrote every corner and the resend carries the first"
            );
            assert_eq!(
                seen[2].region_info.terrain_detail0, corner_zero,
                "the water command resends the terrain it did not move"
            );
            assert_eq!(seen[2].region_info.terrain_start_height00, 2.0);
            assert_eq!(
                seen[3].region_info.terrain_detail0, corner_zero,
                "the fourth command resends the terrain it did not move"
            );
            assert_eq!(
                seen[3].region_info.terrain_start_height00, 2.0,
                "the fourth command's own resend carries corner -1's first height"
            );
        }

        // `Save()` put the four commands' assignments on the row, and the water
        // command's 250 is stored as 250 and not clamped to the viewer panel's
        // 100 m — and it is still 250 after the fourth command's terrain save
        // ran over the row, which is the column that claim is about.
        let SettingsSource::Row(Some(row)) =
            open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                .await
                .unwrap()
        else {
            panic!("the store still carries a row");
        };
        assert_eq!(row.terrain_pbr[0], corner_zero);
        assert_eq!(
            row.terrain_textures, before.terrain_textures,
            "a PBR command leaves the classic set alone"
        );
        for index in 0..4 {
            assert_eq!(
                row.terrain_start_heights[index], 2.0,
                "corner -1 at {index}"
            );
            assert_eq!(
                row.terrain_height_ranges[index], 30.0,
                "corner -1 at {index}"
            );
        }
        assert_eq!(
            row.water_height, 250.0,
            "181 assigns the number, and the terrain command after it left it"
        );
        assert_eq!(row.terrain_raise_limit, before.terrain_raise_limit);
        assert_eq!(row.terrain_lower_limit, before.terrain_lower_limit);
        drop(dir);
    }

    /// A console write whose save fails fans out nothing, which is the pin's
    /// 122 before 124 made observable rather than cited.
    ///
    /// [`a_console_command_moves_the_row_and_resends_the_handshake`] counts the
    /// fan-out and reads the final row, so a worker that fanned out first would
    /// answer both the same. That is measured, not assumed: moving
    /// [`write_console_job`]'s `send_region_handshake_to_all` above its save
    /// leaves `cargo test -p ferroan-region --locked` at 974 passed, 0 failed
    /// over 19 result sections. This test tells the two orders apart, because a
    /// `Save()` that throws escapes the handler before 124 runs and the pin's
    /// viewer is then offered nothing.
    ///
    /// The store is a file that exists and is not a database, so
    /// `open_region_settings` takes neither the missing-file leg — which
    /// answers `Row(None)` and skips the save with a warning — nor a readable
    /// row: SQLite refuses it, which is the `Err` [`save_settings_row`] returns
    /// at its read and which [`run_job`] logs and drops, as the other four
    /// paths do. The worker is **awaited** rather than polled, so an empty feed
    /// is the walk having run and sent nothing and not a fan-out that had not
    /// happened yet; dropping the sender is the worker's stop, and the join is
    /// the point at which no handshake can still be on its way.
    ///
    /// Witness: the fan-out moved above the save reddens this test with one
    /// handshake on the feed.
    #[tokio::test]
    async fn a_console_write_whose_save_fails_fans_out_nothing() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-info-write-console-save-failed");
        let path = dir.path().join("RegionStore.db");
        std::fs::write(&path, b"this file is not a SQLite database").unwrap();
        let store = ObjectStore {
            connection: format!("URI=file:{};UseUTF16Encoding=True", path.display()),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let feed = open_viewer(&frame, Uuid::from_u128(7279)).await;
        // A stand-in for the region's builder, so an empty feed is the walk
        // having run and sent nothing and not the no-builder case.
        frame
            .set_handshake_builder(Arc::new(
                |_agent: Uuid, _settings: &ferroan_scene::TerrainSettings| {
                    ferroan_protocol::msgs::RegionHandshake::default()
                },
            ))
            .unwrap()
            .wait()
            .await
            .unwrap();

        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            Some(store),
            stored_region(),
            None,
        );
        jobs.try_send(RegionWriteJob::Console(
            ferroan_scene::ConsoleWrite::Heights {
                corner: ferroan_scene::ALL_CORNERS,
                low: 2.0,
                high: 30.0,
            },
        ))
        .unwrap();
        drop(jobs);
        worker.await.unwrap();

        // One take: `handshakes` is destructive, and a second call would read
        // the empty queue the first left behind.
        let served = handshakes(&feed);
        assert!(
            served.is_empty(),
            "the save failed, so 124 must not have run: {} handshake(s) on the feed",
            served.len()
        );
        drop(dir);
    }

    /// One take of a feed, split into the `RegionInfo` packets and the
    /// `RegionHandshake` packets it holds, each in queue order (Q622).
    ///
    /// `take_avatar_packets` is destructive, so a test cannot read the two
    /// kinds with two calls on one feed: the second sees the empty queue the
    /// first left behind, and an assertion on it can never fail. A water write
    /// that reused Q621's `sendRegionHandshakeToAll` tail — the one departure
    /// the row's criterion forbids — would then pass a test that read the two
    /// kinds one at a time. Taking the feed once and classifying the whole
    /// batch is what makes "753-755 send no handshake on this path" a claim
    /// this test can lose.
    fn fan_out(
        feed: &ferroan_scene::terse::ViewerFeed,
    ) -> (
        Vec<ferroan_protocol::msgs::RegionInfo>,
        Vec<ferroan_protocol::msgs::RegionHandshake>,
    ) {
        let mut infos = Vec::new();
        let mut handshakes = Vec::new();
        for packet in feed.take_avatar_packets(usize::MAX) {
            match packet {
                AvatarPacket::RegionInfo(info) => infos.push(*info),
                AvatarPacket::RegionHandshake(handshake) => handshakes.push(*handshake),
                _ => {}
            }
        }
        (infos, handshakes)
    }

    /// The stored row once it satisfies `wanted`, read afresh on every pass.
    ///
    /// The water path needs it because its tail runs in the pin's order — 753
    /// fans the packet out and only then 754 stores the row — so seeing a
    /// `RegionInfo` is **not** a barrier for the row, unlike the terrain
    /// methods, which store first (681, 710) and whose tests read the row as
    /// soon as the handshake arrives.
    async fn stored_row_matching(
        connection: &str,
        region: Uuid,
        wanted: impl Fn(&ferroan_scene::RegionSettings) -> bool,
    ) -> ferroan_scene::RegionSettings {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let SettingsSource::Row(Some(row)) =
                    open_region_settings(connection, region, ObjectStoreKind::Sqlite)
                        .await
                        .unwrap()
                else {
                    panic!("the store still carries a row");
                };
                if wanted(&row) {
                    return *row;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the worker stored the row")
    }

    /// One (260) water packet end to end through the worker (Q622): the three
    /// fields land on the frame's live model, `Save()` (754) puts them on the
    /// stored row, and every open viewer is offered a `RegionInfo` carrying
    /// them — and **no** `RegionHandshake`, which is the row's own criterion
    /// and the one thing that tells this path apart from Q621's two terrain
    /// methods (681-683, 710-712). Two viewers, because 753 is
    /// `Scene.ForEachClient` (2202-2209) and one viewer would not tell a walk
    /// from a single send.
    ///
    /// The order is the method's and not the terrain methods': the packet goes
    /// out before the row is stored (753 then 754), so the fan-out is what the
    /// first wait reaches and [`stored_row_matching`] is what the row waits
    /// for. Reading the row when a packet arrives would race the save.
    ///
    /// The last two jobs are a refusal and then a real write, and the real
    /// write's row is the proof the refusal stored nothing: this path has no
    /// answer channel, so the test reads what the fan-out and the row say
    /// rather than a reply.
    #[tokio::test]
    async fn a_water_packet_moves_the_row_and_fans_out_without_a_handshake() {
        let (dir, connection) = scratch_store("water-row");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let feed_one = open_viewer(&frame, Uuid::from_u128(6221)).await;
        let feed_two = open_viewer(&frame, Uuid::from_u128(6222)).await;

        let SettingsSource::Row(Some(row)) =
            open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                .await
                .unwrap()
        else {
            panic!("the fixture store carries a row");
        };
        let before = *row;
        // The model the region installs at startup: the stored row's three
        // fields, which the write below moves.
        let mut model = ferroan_scene::RegionInfoModel::default();
        model.settings.water_height = before.water_height;
        model.settings.terrain_raise_limit = before.terrain_raise_limit;
        model.settings.terrain_lower_limit = before.terrain_lower_limit;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        // A stand-in for the region's builder, so an empty `handshakes` feed is
        // the walk having run and sent nothing and not the no-builder case.
        frame
            .set_handshake_builder(Arc::new(
                |_agent: Uuid, _settings: &ferroan_scene::TerrainSettings| {
                    ferroan_protocol::msgs::RegionHandshake::default()
                },
            ))
            .unwrap()
            .wait()
            .await
            .unwrap();

        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            Some(store),
            stored_region(),
            None,
        );

        // 250 is past the panel's 100 m, so the clamp and the assignment are
        // told apart, and the two limits are inside the method's ranges so the
        // row shows the write and not the seed.
        jobs.try_send(RegionWriteJob::Water(WaterWrite {
            water_height: 250.0,
            terrain_raise_limit: 20.0,
            terrain_lower_limit: -30.0,
        }))
        .unwrap();
        let mut seen_one = Vec::new();
        let mut seen_two = Vec::new();
        let mut hand_one = 0_usize;
        let mut hand_two = 0_usize;
        // One take per feed per pass, classifying the whole batch: a second
        // read of the same feed would see the empty queue the first left
        // behind, and the handshake count would be a claim nothing could lose.
        wait_for(|| {
            let (infos, sent) = fan_out(&feed_one);
            seen_one.extend(infos);
            hand_one += sent.len();
            let (infos, sent) = fan_out(&feed_two);
            seen_two.extend(infos);
            hand_two += sent.len();
            (seen_one.len() == 1 && seen_two.len() == 1).then_some(())
        })
        .await;

        // `Save()` (754) put all of it on the row, and the fields the write
        // does not name keep the row's values.
        let row = stored_row_matching(&connection, stored_region(), |row| {
            row.water_height == 100.0
                && row.terrain_raise_limit == 20.0
                && row.terrain_lower_limit == -30.0
        })
        .await;
        assert_eq!(row.water_height, 100.0);
        assert_eq!(row.terrain_raise_limit, 20.0);
        assert_eq!(row.terrain_lower_limit, -30.0);
        assert_eq!(row.terrain_textures, before.terrain_textures);
        assert_eq!(
            row.terrain_start_heights, before.terrain_start_heights,
            "the water write leaves the elevations alone"
        );

        // The packet claims, on the data one take per feed produced. 754 runs
        // after 753 on the same job, so the row above is a barrier for the
        // fan-out, and this last take closes the window a 5 ms poll leaves
        // between `send_region_info_to_all`'s two sends: a handshake that
        // landed one poll late is counted here rather than missed by both
        // readers.
        let (extra_one, late_one) = fan_out(&feed_one);
        let (extra_two, late_two) = fan_out(&feed_two);
        seen_one.extend(extra_one);
        seen_two.extend(extra_two);
        hand_one += late_one.len();
        hand_two += late_two.len();
        for (seen, hand) in [(&seen_one, hand_one), (&seen_two, hand_two)] {
            assert_eq!(seen.len(), 1, "one packet per open client");
            assert_eq!(
                seen[0].region_info.water_height, 100.0,
                "730 clamps to the panel maximum, not the property's 8000"
            );
            assert_eq!(seen[0].region_info.terrain_raise_limit, 20.0);
            assert_eq!(seen[0].region_info.terrain_lower_limit, -30.0);
            assert_eq!(hand, 0, "753-755 send no handshake on this path");
        }

        // 728-729: a value that is not a number returns before the first
        // assignment, so it neither stores nor fans out. The job behind it is
        // the barrier: its 754 puts 10.0 on the row only after its own 753 has
        // gone out, so once the row reads 10.0 the feed holds exactly the one
        // packet the refusal did not produce.
        jobs.try_send(RegionWriteJob::Water(WaterWrite {
            water_height: f32::NAN,
            terrain_raise_limit: 20.0,
            terrain_lower_limit: -30.0,
        }))
        .unwrap();
        jobs.try_send(RegionWriteJob::Water(WaterWrite {
            water_height: 10.0,
            terrain_raise_limit: 20.0,
            terrain_lower_limit: -30.0,
        }))
        .unwrap();
        let row =
            stored_row_matching(&connection, stored_region(), |row| row.water_height == 10.0).await;
        assert_eq!(row.water_height, 10.0);
        assert_eq!(
            row.terrain_raise_limit, 20.0,
            "the refusal stored nothing and the write after it changed only the water"
        );
        let (refused, refused_sent) = fan_out(&feed_one);
        assert_eq!(refused.len(), 1, "the refusal fanned out no packet");
        assert_eq!(refused[0].region_info.water_height, 10.0);
        assert!(
            refused_sent.is_empty(),
            "the write after the refusal carries no handshake either"
        );
        drop(dir);
    }

    /// How many times a limit id has reported in this process, read from
    /// `ferroan_diag::metrics()`, in the shape the crate's groups tests use
    /// (`groups.rs`'s own helper). The rendered ring is not the evidence:
    /// `ferroan_diag` logs at most one line per id per `RATE_INTERVAL` and
    /// counts the rest as suppressed, while `count_hit` runs before that check
    /// in `finish_record` and always increments, so a second report of the same
    /// id leaves no line to find.
    fn limit_hits(id: &str, action: &str) -> u64 {
        let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// The tests below are the only ones in this crate that move the
    /// `region.terrain-blocks` counter, and libtest runs their bodies in
    /// parallel against one process-global diagnostics state, so they share
    /// this mutex: a cut from one landing between another's `before` snapshot
    /// and its re-read would satisfy the counter delta even when that read
    /// never reported. Each holds the guard for its whole body.
    static TERRAIN_BLOCKS_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_terrain_blocks_serial() -> std::sync::MutexGuard<'static, ()> {
        TERRAIN_BLOCKS_SERIAL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// One converting `textureheights` block, `index` counting from the
    /// packet's first. The corner cycles over the pin's four, so a cut that
    /// reordered the packet would be visible in the kept prefix's corners.
    fn terrain_block(index: usize) -> TerrainWrite {
        TerrainWrite::Heights {
            corner: (index % 4) as i32,
            low: index as f32,
            high: index as f32 + 1.0,
        }
    }

    /// A packet past [`TERRAIN_BLOCKS_PER_PACKET`] is cut to the bound before
    /// it is queued and the cut reports (Q621, the first-pass review's heights
    /// finding). The pin's `foreach` (11059, 11077) fires one event per
    /// parameter block and each handler saves and fans out
    /// (`EstateManagementModule.cs` 681-683, 710-712), with no bound on the
    /// count beyond the wire, so one 4096-byte `textureheights` datagram can
    /// carry about 800 converting blocks and each would cost this worker a
    /// settings read-modify-write plus a fan-out to every open viewer while the
    /// region-info writes queued behind it wait. The kept blocks are the
    /// packet's own prefix in its own order.
    ///
    /// The 800 is the wire's own worst case, not an invented one: `"0 0 0"`
    /// converts at five bytes, so the 4089 bytes a plain 4096-byte datagram
    /// leaves carry about 800 of them (docs/found/Q621.md bullet 16).
    #[test]
    fn a_packet_past_the_block_bound_is_cut_and_reports() {
        let _serial = lock_terrain_blocks_serial();
        let packet: Vec<TerrainWrite> = (0..800).map(terrain_block).collect();
        let expected: Vec<TerrainWrite> =
            (0..TERRAIN_BLOCKS_PER_PACKET).map(terrain_block).collect();
        let before = limit_hits(ferroan_diag::REGION_TERRAIN_BLOCKS, "truncate");
        let kept = cut_terrain_writes(packet);
        assert_eq!(
            kept.len(),
            TERRAIN_BLOCKS_PER_PACKET,
            "the cut leaves the bound's worth of blocks, not the packet's"
        );
        assert_eq!(
            kept, expected,
            "the kept blocks are the packet's own prefix in its own order"
        );
        assert!(
            limit_hits(ferroan_diag::REGION_TERRAIN_BLOCKS, "truncate") > before,
            "the cut reports through region.terrain-blocks"
        );
    }

    /// A packet the bound does not reach is kept whole and reports nothing, so
    /// the bound is a capacity and not a charge every packet pays. The case is
    /// the bound's own size, which is what an off-by-one cutting at one fewer
    /// would fail here, and a viewer's four-corner packet is well inside it.
    #[test]
    fn a_packet_within_the_block_bound_is_kept_whole_and_silent() {
        let _serial = lock_terrain_blocks_serial();
        let packet: Vec<TerrainWrite> = (0..TERRAIN_BLOCKS_PER_PACKET).map(terrain_block).collect();
        let expected = packet.clone();
        let before = limit_hits(ferroan_diag::REGION_TERRAIN_BLOCKS, "truncate");
        let kept = cut_terrain_writes(packet);
        assert_eq!(kept, expected, "a packet at the bound is kept whole");
        assert_eq!(
            limit_hits(ferroan_diag::REGION_TERRAIN_BLOCKS, "truncate"),
            before,
            "a packet at the bound reports nothing"
        );
    }

    /// A (260) `estatechangecovenantid` packet end to end through the worker
    /// (Q724): the ids land on the frame's live model, `Save()` (795) puts
    /// them on the stored row — the packet's last id wins, carrying the one
    /// stamp the region took when the pin's `foreach` would have run — and the
    /// write itself pushes no packet to any open viewer, the frame's own coarse
    /// beats inside the window being counted from the frame loop's clock rather
    /// than allowed. The pin's tail is `Save()` and
    /// `TriggerRegionInfoChange()` (795-796) and no handshake: the row's own
    /// words are "Viewers already in the region are not pushed", and the
    /// trigger's only subscriber is `EstateModule`'s covenant check
    /// (`EstateModule.cs` 164-184), whose only effect is the connector post
    /// to the estate's other regions (Q725) — a post this row's rig carries no
    /// connector for, so the trigger is inert here and the witness below is
    /// the row and the model alone. The (203) reply after the write reads the
    /// same model, so it
    /// carries the stored id and stamp back: the write and the read wired
    /// through the real path, the two halves the row closes on.
    #[tokio::test]
    async fn a_covenant_packet_stores_the_last_id_and_pushes_nobody() {
        let (dir, connection) = scratch_store("covenant-row");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let viewer = Uuid::from_u128(131);

        // A second viewer that is a root, arrived before the one this row
        // observes attaches. Two facts make it necessary. `send_coarse_locations`
        // walks the *viewers* for its list of roots and asks each one's presence
        // whether its body is a child, so a presence with no circuit behind it is
        // not a root at all; and `is_child` reads `!actor` beside the child flag,
        // so a pose alone seats an agent that has not arrived and is still not a
        // root. With no root in the region the gate's list stays empty,
        // `CoarseState::packet` answers with one empty `CoarseLocations` and then
        // suppresses itself while that list stays empty, and the gate has exactly
        // one packet to give in the whole run.
        //
        // That silence is what made the old check blind. A broadcast in the
        // write's own tail is the same suppressed call as the gate's, so plant
        // and gate were one packet that neither a count nor an order could
        // separate: whichever ran first spent the state and the other was
        // answered with nothing. With a root viewer present the gate answers
        // every beat, and what the write owes the observed feed becomes a
        // countable difference.
        //
        // The root rides a second viewer rather than the observed one, so the
        // viewer under observation stays the presence-free viewer it was:
        // rootness is what the pin's sim-stats reporter keys on, and this row's
        // feed must stay the one that reporter never names.
        let root = Uuid::from_u128(132);
        frame
            .arrive(root, presence(), [0.0, 1.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        let _root_feed = open_viewer(&frame, root).await;

        let feed = open_viewer(&frame, viewer).await;

        // The row as the region loaded it, installed as the live model — the
        // estate the fresh defaults give: "My Estate", no owner.
        let SettingsSource::Row(Some(row)) =
            open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                .await
                .unwrap()
        else {
            panic!("the fixture store carries a row");
        };
        let before = *row;
        frame
            .set_region_info_model(ferroan_scene::RegionInfoModel::new(
                "Write Fixture",
                "Basic",
                CAPACITY,
                15_000,
                Some(&before),
                None,
            ))
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_ne!(before.covenant, Uuid::from_u128(0x72401));

        // The control, taken before the write is posted: this feed does carry
        // the gate's packets, and one beat names the root viewer seated above.
        // Without it the count below could pass on a feed nothing reaches, which
        // is the shape of the check this replaces.
        let gate_pushed = take_through_a_gate_packet(&feed).await;
        let gate = coarse_among(&gate_pushed);
        assert_eq!(
            gate.len(),
            1,
            "the frame's coarse gate left {} coarse packet(s) on the feed beside \
             its own next one",
            gate.len()
        );
        let locations = gate[0];
        assert_eq!(
            locations.agents,
            vec![root],
            "the gate's list of roots is not the root viewer seated above: \
             {locations:?}"
        );
        assert_eq!(
            locations.locations.len(),
            1,
            "the gate named {} location(s) for a region carrying one root viewer: \
             {locations:?}",
            locations.locations.len()
        );
        assert_eq!(
            locations.you, -1,
            "the gate placed the observed viewer inside its own root list, and \
             that viewer carries no presence: {locations:?}"
        );

        // The frame's own count, read after that drain and before the write is
        // posted. The beats due between this reading and the one taken after the
        // row are the gate's whole claim on the feed inside the window, so the
        // window is measured against the frame loop's clock and not against the
        // host's.
        let mut before = frames_of(&frame).await;

        // The control drain and this reading are two moments apart, and a beat
        // can complete between them: `tick` counts the frame first and then runs
        // the gate, so such a beat's packet is left on the feed after the drain
        // while this reading already counts its frame, and the bound below would
        // not count it. The poll would drain that packet into `seen` and
        // `coarse.len() <= bound` would redden on the gate's own schedule — the
        // very flake this row exists to remove. Close the gap: drain once more
        // and discard, and while a drain comes back not empty re-read the count
        // and drain again, until a reading is followed by an empty drain. The
        // feed's queue is mutex-ordered against the gate's push, so an empty
        // drain here means every packet the poll takes was pushed by a tick that
        // completed after this reading, and its frame is past the count the bound
        // is taken from. The gate is the only sender of avatar packets to this
        // feed in this phase and it runs four and a half seconds apart, so the
        // loop settles on the turn after the first reading.
        loop {
            let stray = feed.take_avatar_packets(usize::MAX);
            if stray.is_empty() {
                break;
            }
            before = frames_of(&frame).await;
        }

        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            Some(store),
            stored_region(),
            None,
        );

        // A two-id packet: the pin's `foreach` fires one event per block, so
        // the worker writes and saves each, and the last id is what remains.
        let first = Uuid::from_u128(0x72401);
        let last = Uuid::from_u128(0x72402);
        jobs.try_send(RegionWriteJob::Covenant(CovenantWriteJob {
            ids: vec![first, last],
            at: 1_700_000_123,
        }))
        .unwrap();

        // The feed is drained on every turn of this poll and not once at the end.
        // `AvatarPackets::push` replaces the coarse packet already waiting at the
        // back of the queue, so the queue can never hold two coarse packets and a
        // window spanning two gate periods reads as one; this poll is bounded by
        // ten seconds against a gate period of four and a half, so that window is
        // reachable and a count taken at the end would ask the feed for a number it
        // cannot hold. Drained five milliseconds apart against a four and a half
        // second period, each beat's packet is taken before the next one arrives.
        let mut seen: Vec<AvatarPacket> = Vec::new();
        let row = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                seen.extend(feed.take_avatar_packets(usize::MAX));
                if let SettingsSource::Row(Some(row)) =
                    open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
                        .await
                        .unwrap()
                    && row.covenant == last
                {
                    break *row;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the worker stored the covenant");
        assert_eq!(row.covenant, last, "the packet's last id won the row");
        assert_eq!(
            row.covenant_datetime, 1_700_000_123,
            "the save carried the stamp the region took when the pin's walk \
             would have run, not the seed's"
        );

        // Nobody was pushed by the write, and this says it exactly. The window
        // runs from the reading taken before the job was posted to the one taken
        // after the row was stored, and the frame leg of the job answers before
        // `Save()` writes the row, so whatever the write's tail sent has landed
        // by then and is in `seen`, which the poll above drains as it arrives.
        //
        // The pin's tail is `Save()` then `TriggerRegionInfoChange()`
        // (`EstateManagementModule.cs` 795-796), whose broadcaster walks scene
        // presences (`Scene.cs` 1804); the covenant request the frame answers is
        // two assignments and a reply, so a packet past the bound is a fan-out
        // this row did not authorize.
        //
        // The bound is the gate's beats due inside the window, counted from the
        // frame loop's own clock, and it is an upper bound and not an equality:
        // a beat the window counts can leave no packet on the feed, its tick
        // completing after the drain below or its packet coalescing into the one
        // already waiting. What makes the bound one the gate cannot exceed is the
        // close-the-gap drain above the reading: every packet in `seen` was
        // pushed by a tick that completed after the count the bound is taken
        // from, so a packet past the bound is not the gate's but a fan-out this
        // row did not authorize.
        seen.extend(feed.take_avatar_packets(usize::MAX));
        let after = frames_of(&frame).await;
        let pushed = seen;
        let coarse = coarse_among(&pushed);
        // The kinds are named before the number is counted. A count of coarse
        // packets alone would let a fan-out of any other kind through, and the
        // check it repairs asked for an empty feed: the frame's gate is the only
        // sender this window authorizes, so a packet that is not the gate's does
        // not belong here whatever it is called.
        assert_eq!(
            pushed.len(),
            coarse.len(),
            "the covenant write's window left {} packet(s) on the feed of a viewer \
             the write must not fan out to, and they are not coarse locations; \
             everything on the feed was {pushed:?}",
            pushed.len() - coarse.len(),
        );
        let beats = coarse_beats_due(before, after);
        let bound = usize::try_from(beats).expect("a count of frames is never negative");
        assert!(
            coarse.len() <= bound,
            "the covenant write's window ran from frame {before} to frame {after} \
             and spans {beats} coarse beat(s), so the gate can have put at most \
             {bound} coarse packet(s) on this feed, and the feed holds {} for a \
             viewer already in the region; everything on the feed was {pushed:?}",
            coarse.len(),
        );

        // The (203) reply reads the same model the write moved: the stored
        // id, the stamp, and the estate's fresh defaults.
        frame.estate_covenant_request(viewer).unwrap();
        let reply = wait_for(|| {
            feed.take_avatar_packets(usize::MAX)
                .into_iter()
                .find_map(|packet| match packet {
                    AvatarPacket::EstateCovenantReply(reply) => Some(*reply),
                    _ => None,
                })
        })
        .await;
        assert_eq!(
            reply.data.covenant_id, last,
            "the reply answers the stored covenant"
        );
        assert_eq!(
            reply.data.covenant_timestamp, 1_700_000_123,
            "the reply's timestamp is the stored stamp"
        );
        assert_eq!(
            reply.data.estate_owner_id,
            Uuid::nil(),
            "the estate's fresh owner, as the model holds it"
        );
        assert_eq!(
            reply.data.estate_name, b"My Estate\0",
            "the estate's fresh name through the one-byte-length cut"
        );
        drop(dir);
    }

    /// The covenant trigger (Q725) through the same worker: the pin's tail is
    /// `Save()` then `TriggerRegionInfoChange()` (`EstateManagementModule.cs`
    /// 795-796), and the trigger's only subscriber is the covenant check, so
    /// each id's save is followed by one post naming the covenant the model
    /// carried when that id's turn came. Two ids, two posts, in the packet's
    /// order. The connector's own dedup and record are `estate_connector`'s
    /// rows; this is the wiring, and the rig carries no store so the save leg
    /// skips itself as the pin's subscriber-less `Save()` does.
    #[tokio::test]
    async fn a_covenant_packet_triggers_the_connector_after_each_save() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut model = ferroan_scene::region_info::RegionInfoModel::default();
        model.estate.estate_id = 42;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let (connector, mut sent) = connector_with(Arc::clone(&frame), stored_region());
        let _worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            None,
            stored_region(),
            Some(connector),
        );

        let first = Uuid::from_u128(0x72501);
        let last = Uuid::from_u128(0x72502);
        jobs.try_send(RegionWriteJob::Covenant(CovenantWriteJob {
            ids: vec![first, last],
            at: 1_700_000_456,
        }))
        .unwrap();

        for covenant in [first, last] {
            let job = tokio::time::timeout(std::time::Duration::from_secs(10), sent.recv())
                .await
                .expect("the worker ran the trigger")
                .expect("the queue is open");
            assert_eq!(
                job,
                SendJob::UpdateCovenant {
                    estate_id: 42,
                    covenant
                },
                "the post names the live estate and the covenant this id landed"
            );
        }
        assert!(sent.try_recv().is_err(), "one id, one post");
    }

    /// Poll the stored row until a covenant write has stamped it `stamp`, and
    /// answer the covenant that write left (Q724). Only `save_covenant_row`
    /// moves that column, so a job that wrote nothing — or that wrote and
    /// skipped its save — times out here instead of letting the test describe a
    /// row the worker never finished.
    async fn wait_covenant_row(connection: &str, stamp: i32) -> (Uuid, i32) {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if let SettingsSource::Row(Some(row)) =
                    open_region_settings(connection, stored_region(), ObjectStoreKind::Sqlite)
                        .await
                        .unwrap()
                    && row.covenant_datetime == stamp
                {
                    break (row.covenant, row.covenant_datetime);
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the worker stored the covenant")
    }

    /// The two covenant rows the fixture records that no other covenant test
    /// here reaches (Q724): `covenant260 write zero_id` and
    /// `covenant260 write same_id` (`fixtures/region-write/cases/covenant260.txt`), each
    /// `saves=1` with `saved_covenant` equal to the id that was written. The
    /// pin's `HandleChangeEstateCovenantRequest`
    /// (`EstateManagementModule.cs` 787-796) assigns, saves and triggers
    /// unconditionally: it carries no zero-id guard, unlike the terrain writes'
    /// `if (texture.IsZero()) return;` at 637-638, and it never compares the
    /// incoming id against the covenant the settings already hold. The test
    /// above walks two non-nil ids that differ from the seed, so a mutant that
    /// added either guard — a refusal of the nil id, or an early-out when the
    /// held id equals the new one — would leave it green, and these three jobs
    /// are what redden it.
    ///
    /// The oracle re-seeds before every row (`Program.cs` 1078-1092), so its
    /// three write rows are three facts read independently; this walks one live
    /// model in the fixture's order and reads each off the stored row, which is
    /// the pin's `Save()` (795) landing every time. The first job's id differs
    /// from the seed's, which makes the second — the same id the model now
    /// holds — the `same_id` case, and the third writes zero over that non-nil
    /// id, the `zero_id` case.
    #[tokio::test]
    async fn a_covenant_packet_stores_a_zero_id_and_re_stamps_a_repeat() {
        let (dir, connection) = scratch_store("covenant-zero-and-same");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let viewer = Uuid::from_u128(132);
        let feed = open_viewer(&frame, viewer).await;

        // The seed the pin's own cases start from: a covenant and a stamp that
        // no job below writes first, so each of the three is a change.
        let mut model = ferroan_scene::RegionInfoModel::default();
        model.settings.covenant = Uuid::from_u128(0x72400);
        model.settings.covenant_changed = 1_234_567;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();

        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(
            Arc::clone(&frame),
            inbox,
            Some(store),
            stored_region(),
            None,
        );

        // `new_id`: the packet's id replaces the seed's.
        let moved = Uuid::from_u128(0x72401);
        jobs.try_send(RegionWriteJob::Covenant(CovenantWriteJob {
            ids: vec![moved],
            at: 1_700_000_100,
        }))
        .unwrap();
        let (covenant, stamp) = wait_covenant_row(&connection, 1_700_000_100).await;
        assert_eq!(covenant, moved, "the packet's id won the row");
        assert_eq!(
            stamp, 1_700_000_100,
            "the stamp the region took for the packet"
        );

        // `same_id`: the id the model already holds, written again. The handler
        // does not compare, so the row is saved a second time and carries the
        // new stamp; an early-out would leave it at 1_700_000_100 and time out.
        jobs.try_send(RegionWriteJob::Covenant(CovenantWriteJob {
            ids: vec![moved],
            at: 1_700_000_101,
        }))
        .unwrap();
        let (covenant, stamp) = wait_covenant_row(&connection, 1_700_000_101).await;
        assert_eq!(covenant, moved, "the held id is what the row still holds");
        assert_eq!(stamp, 1_700_000_101, "the repeat re-stamped and saved");

        // `zero_id`: a nil covenant over that non-nil id. The handler has no
        // zero guard, so the nil lands like any other id.
        jobs.try_send(RegionWriteJob::Covenant(CovenantWriteJob {
            ids: vec![Uuid::nil()],
            at: 1_700_000_102,
        }))
        .unwrap();
        let (covenant, stamp) = wait_covenant_row(&connection, 1_700_000_102).await;
        assert_eq!(covenant, Uuid::nil(), "a zero covenant stores");
        assert_eq!(stamp, 1_700_000_102, "and it carries its own stamp");

        // The (204) reply reads the model those writes left, so the stored row
        // and the reply agree on both fields.
        frame.estate_covenant_request(viewer).unwrap();
        let reply = wait_for(|| {
            feed.take_avatar_packets(usize::MAX)
                .into_iter()
                .find_map(|packet| match packet {
                    AvatarPacket::EstateCovenantReply(reply) => Some(*reply),
                    _ => None,
                })
        })
        .await;
        assert_eq!(reply.data.covenant_id, Uuid::nil());
        assert_eq!(reply.data.covenant_timestamp, 1_700_000_102);
        drop(dir);
    }

    /// A covenant packet past [`COVENANT_BLOCKS_PER_PACKET`] is cut to the
    /// bound before it is queued and the cut reports (Q724, D257). The pin's
    /// `foreach` (11140-11144) fires one event per parameter block and each
    /// handler stores the row (`EstateManagementModule.cs` 793-795), with no
    /// bound on the count beyond the wire, so one 4096-byte datagram can carry
    /// about 100 converting hyphenated-id blocks and each would cost this
    /// worker a settings read-modify-write while the region-info and terrain
    /// writes queued behind it wait. The kept ids are the packet's own prefix
    /// in its own order.
    #[test]
    fn a_covenant_packet_past_the_bound_is_cut_and_reports() {
        let _serial = lock_covenant_blocks_serial();
        let packet: Vec<Uuid> = (1..=100).map(Uuid::from_u128).collect();
        let expected: Vec<Uuid> = (1..=COVENANT_BLOCKS_PER_PACKET as u128)
            .map(Uuid::from_u128)
            .collect();
        let before = limit_hits(ferroan_diag::REGION_COVENANT_BLOCKS, "truncate");
        let kept = cut_covenant_ids(packet);
        assert_eq!(
            kept.len(),
            COVENANT_BLOCKS_PER_PACKET,
            "the cut leaves the bound's worth of ids, not the packet's"
        );
        assert_eq!(
            kept, expected,
            "the kept ids are the packet's own prefix in its own order"
        );
        assert!(
            limit_hits(ferroan_diag::REGION_COVENANT_BLOCKS, "truncate") > before,
            "the cut reports through region.covenant-blocks"
        );
    }

    /// A covenant packet the bound does not reach is kept whole and reports
    /// nothing, so the bound is a capacity and not a charge every packet
    /// pays. The case is the bound's own size, and a viewer's covenant dialog
    /// sends one block, well inside it.
    #[test]
    fn a_covenant_packet_within_the_bound_is_kept_whole_and_silent() {
        let _serial = lock_covenant_blocks_serial();
        let packet: Vec<Uuid> = (1..=COVENANT_BLOCKS_PER_PACKET as u128)
            .map(Uuid::from_u128)
            .collect();
        let expected = packet.clone();
        let before = limit_hits(ferroan_diag::REGION_COVENANT_BLOCKS, "truncate");
        let kept = cut_covenant_ids(packet);
        assert_eq!(kept, expected, "a packet at the bound is kept whole");
        assert_eq!(
            limit_hits(ferroan_diag::REGION_COVENANT_BLOCKS, "truncate"),
            before,
            "a packet at the bound reports nothing"
        );
    }

    /// The tests above are the only ones in this crate that move the
    /// `region.covenant-blocks` counter, and libtest runs their bodies in
    /// parallel against one process-global diagnostics state, so they share
    /// this mutex, as the terrain bound's does: a cut from one landing
    /// between another's `before` snapshot and its re-read would satisfy the
    /// counter delta even when that read never reported. Each holds the guard
    /// for its whole body.
    static COVENANT_BLOCKS_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_covenant_blocks_serial() -> std::sync::MutexGuard<'static, ()> {
        COVENANT_BLOCKS_SERIAL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The pin's `Save()` (565, 628) persists the whole in-memory
    /// `RegionSettings`, so a throwing write's prefix — the keys the model
    /// holds and the store never saw — is stored by the next successful
    /// write, and the row a restart reloads agrees with the `RegionInfo`
    /// packet the throw's write never sent. The sequence is the failing
    /// case: a cap body whose two-byte binary `agent_limit` throws after
    /// `block_terraform` (the 500, the model keeps the key, nothing stores),
    /// then a body that succeeds and names other keys. On the row-per-job
    /// save the prefix never lands: the row keeps `block_terraform` false
    /// while the packet the second write fans out says true.
    #[tokio::test]
    async fn a_throwing_write_s_prefix_lands_on_the_next_save() {
        let (dir, connection) = scratch_store("cap-prefix");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let rig = rig(Some(store)).await;
        // The first body is the fixture's `cap partial-throw` map, and the
        // walk's own order decides which keys it can put behind the throw:
        // `block_terraform` (746) assigns, the binary `agent_limit` (758)
        // throws (`OSDBinary.AsInteger`'s `value[3]` read, StructuredData.cs
        // 1727-1730) and `prim_bonus`, `sim_access` and `restrict_pushobject`
        // — the three the walk reaches after it — are never reached, which
        // `a_throwing_binary_stops_the_later_keys` asserts on this same map.
        // `allow_damage` is walked at 752, before the throw, so it is not a
        // key this body can leave behind one; the second body names it.
        let first = map_of(&[
            ("block_terraform", Llsd::Boolean(true)),
            ("agent_limit", Llsd::Binary(vec![1, 2])),
            ("prim_bonus", Llsd::Real(2.0)),
            ("sim_access", Llsd::Integer(20)),
            ("restrict_pushobject", Llsd::Boolean(true)),
        ]);
        let answer = rig
            .caps
            .handle(exchange("POST", to_xml(&Llsd::Map(first))))
            .await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
        let source = open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        let SettingsSource::Row(Some(row)) = source else {
            panic!("the store has a row");
        };
        assert!(
            !row.block_terraform,
            "the throw path stored nothing — the model's prefix is still in memory"
        );
        // The second body: the full tail. `block_fly` assigns, `sim_access`
        // 13 is the bucket 0 (610-617, the fixture's
        // `cap bucket-sim_access-13` row), and `block_terraform` — which the
        // model holds from the first write — is not named.
        let second = map_of(&[
            ("block_fly", Llsd::Boolean(true)),
            ("allow_damage", Llsd::Boolean(false)),
            ("sim_access", Llsd::Integer(13)),
        ]);
        let answer = rig
            .caps
            .handle(exchange("POST", to_xml(&Llsd::Map(second))))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let source = open_region_settings(&connection, stored_region(), ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        let SettingsSource::Row(Some(row)) = source else {
            panic!("the store has a row");
        };
        assert!(
            row.block_terraform,
            "the whole-object save carries the throwing write's prefix"
        );
        assert!(row.block_fly, "the second write's own key");
        assert_eq!(row.maturity, 0, "sim_access 13 is the bucket 0");
        assert!(!row.allow_damage, "the second write's own key");
        drop(dir);
    }

    /// A queue past its bound is refused with the `region.info-writes`
    /// readout and the 500. The pin writes synchronously on the HTTP thread
    /// and has no such bound; this is Ferroan's (docs/LIMITS.md).
    #[tokio::test]
    async fn a_full_queue_is_refused_with_the_readout() {
        // Holds the `region.info-writes` refusal mutex for the whole body: the
        // console's full-queue test reads this counter exactly under the same
        // guard, and a refusal from either landing in the other's window would
        // satisfy that delta. See `INFO_WRITES_SERIAL`.
        let _serial = INFO_WRITES_SERIAL.lock().await;
        let agent = Uuid::from_u128(AGENT);
        let frame = present_frame(agent).await;
        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let caps = RegionInfoWriteCaps::new(
            Some(Arc::clone(&frame)),
            CAPACITY,
            jobs.clone(),
            gate_for(agent),
        );
        // Fill the queue with jobs no worker will take.
        for _ in 0..WRITE_QUEUE {
            jobs.try_send(RegionWriteJob::Info(RegionInfoWriteJob {
                write: RegionInfoWrite::default(),
                stage: WriteStage::Full,
                reply: None,
            }))
            .unwrap();
        }
        // The cap's own write is past the bound: refused.
        let answer = caps.handle(exchange("POST", body(&three_keys()))).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
        drop(inbox);
    }

    /// A gone worker is the closed queue: refused with the 500 and the log
    /// line, never a hang.
    #[tokio::test]
    async fn a_gone_worker_is_refused() {
        let agent = Uuid::from_u128(AGENT);
        let frame = present_frame(agent).await;
        let (jobs, inbox) = mpsc::channel(1);
        drop(inbox);
        let caps =
            RegionInfoWriteCaps::new(Some(Arc::clone(&frame)), CAPACITY, jobs, gate_for(agent));
        let answer = caps.handle(exchange("POST", body(&three_keys()))).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    }

    /// The cap through the real HTTP path: the seed answers the cap's URL
    /// and a POST to that URL is the write, the way `ParcelIdCaps`'
    /// end-to-end test does for `RemoteParcelRequest`. The estate owner is
    /// present and gets the 200; an agent the scene has never seen gets the
    /// 401; a GET is the 404.
    #[tokio::test]
    async fn the_cap_answers_over_http() {
        use std::net::SocketAddr;
        let agent = Uuid::from_u128(AGENT);
        let frame = present_frame(agent).await;
        let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
        let _worker = spawn_write_worker(Arc::clone(&frame), inbox, None, stored_region(), None);
        let caps = Arc::new(RegionInfoWriteCaps::new(
            Some(Arc::clone(&frame)),
            CAPACITY,
            jobs,
            gate_for(agent),
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let base = format!("http://{address}");
        let mut grants = CapGrantSet::default();
        grants.grant(CAP_NAME, CapTarget::Local);
        let registry = CapsRegistry::with_grants(&base, grants, Some(caps.service())).unwrap();
        registry
            .register_agent(&format!("/CAPS/{agent}0000/"), agent)
            .unwrap();
        let stranger = Uuid::from_u128(77);
        registry
            .register_agent(&format!("/CAPS/{stranger}0000/"), stranger)
            .unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                registry
                    .router()
                    .into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        let client = reqwest::Client::new();
        let mut names = Llsd::new_array();
        names.push(Llsd::String(CAP_NAME.to_owned()));
        let seeded = client
            .post(format!("{base}/CAPS/{agent}0000/"))
            .header("content-type", "application/llsd+xml")
            .body(to_xml(&names))
            .send()
            .await
            .unwrap();
        assert_eq!(seeded.status(), reqwest::StatusCode::OK);
        let seed_map = ferroan_llsd::from_xml(&seeded.bytes().await.unwrap()).unwrap();
        let url = seed_map.get(CAP_NAME).as_str().to_owned();
        assert!(url.starts_with(&base), "{url}");

        // The owner's POST is the write.
        let posted = client
            .post(&url)
            .body(body(&three_keys()))
            .send()
            .await
            .unwrap();
        assert_eq!(posted.status(), reqwest::StatusCode::OK);

        // The agent the scene has never seen is the 401.
        let mut stranger_names = Llsd::new_array();
        stranger_names.push(Llsd::String(CAP_NAME.to_owned()));
        let stranger_seeded = client
            .post(format!("{base}/CAPS/{stranger}0000/"))
            .header("content-type", "application/llsd+xml")
            .body(to_xml(&stranger_names))
            .send()
            .await
            .unwrap();
        assert_eq!(stranger_seeded.status(), reqwest::StatusCode::OK);
        let stranger_map = ferroan_llsd::from_xml(&stranger_seeded.bytes().await.unwrap()).unwrap();
        let stranger_url = stranger_map.get(CAP_NAME).as_str().to_owned();
        let refused = client
            .post(&stranger_url)
            .body(body(&three_keys()))
            .send()
            .await
            .unwrap();
        assert_eq!(refused.status(), reqwest::StatusCode::UNAUTHORIZED);

        // Another method is the 404.
        let method = client.get(&url).send().await.unwrap();
        assert_eq!(method.status(), reqwest::StatusCode::NOT_FOUND);
    }

    // ---- Q717 (P5.13g): the region-settings reopen ----
    //
    // The row closes on a viewer region-info write and the same store
    // reopened, in both directions, with the viewer seeing the same region
    // flags. The pin's side of the flags is the `flags` group of
    // fixtures/region-write/cases/flags.txt: the pin's own
    // `EstateManagementModule.HandleRegionInfoRequest`
    // (EstateManagementModule.cs 1894-1920) through a capturing client, the
    // args `LLClientView.SendRegionInfoToEstateMenu` (6635-6677) writes into
    // the `RegionInfo` packet — the block `SendRegionInfoPacketToAll`
    // (2202-2210) fans out on every write. The store's side is the
    // regionstore oracle's own writer and loader (`settings-store`,
    // `settings-read`), the pin's `SQLiteSimulationData` on the row these
    // tests leave or read. The gate is the writer round trip's:
    // `FERROAN_REGIONSTORE=1` with `FERROAN_REGIONSTORE_ORACLE` set; without
    // it both tests skip, as every oracle-backed test does.

    /// The regionstore oracle's settings decoy region — the Q225 writer's own
    /// test region, which `settings-store` fills and `settings-read` loads
    /// back through the pin's loader.
    const REOPEN_DECOY_REGION: u128 = 0x7e45_0000_0000_4000_8000_0000_0000_0225;

    /// The oracle gate: the DLL path when the runner set it, `None` with the
    /// skip line when it did not.
    fn reopen_gate() -> Option<String> {
        if std::env::var("FERROAN_REGIONSTORE").ok().as_deref() != Some("1") {
            eprintln!("regionwrite reopen skipped");
            return None;
        }
        Some(std::env::var("FERROAN_REGIONSTORE_ORACLE").unwrap())
    }

    /// One regionstore oracle settings command and its parsed dump: the pin's
    /// own loaded object, the channel the writer's round trip reads.
    fn reopen_dump(
        dll: &str,
        command: &str,
        db: &str,
        region: &str,
        pin: &str,
    ) -> serde_json::Value {
        let output = std::process::Command::new("dotnet")
            .arg(dll)
            .args([command, db, region, pin])
            .env("MSBUILDDISABLENODEREUSE", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let dump: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            dump["pin"].as_str(),
            Some(pin),
            "{command} ran at another pin"
        );
        assert_eq!(
            dump["region"].as_str(),
            Some(region),
            "{command} read another region"
        );
        dump
    }

    /// One `flags` line of `fixtures/region-write/cases/flags.txt`, parsed
    /// into its fields. The file is digest-pinned by
    /// `fixtures/region-write/digests/flags.txt` and re-run by
    /// `cargo xtask region-write verify`, and the reopen gate now pins it
    /// itself before the proofs run, so what these compares carry is the
    /// pin's own sender's recorded answer, not a transcription of it. A token
    /// without `=` between the arrow and the line's end is refused rather
    /// than dropped: the pin's `Capture` writes free text (`simName=…`) into
    /// the line, and a recorded value carrying a space would split into
    /// tokens a silent parse loses, truncating the field instead of failing
    /// on it.
    fn flags_row(name: &str) -> Vec<(String, String)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/region-write/cases/flags.txt");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("the fixture: {error}"));
        let prefix = format!("flags {name} -> ");
        let line = text
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("the fixture carries no `flags {name}` line"));
        line[prefix.len()..]
            .split(' ')
            .map(|part| {
                part.split_once('=')
                    .unwrap_or_else(|| panic!("the flags {name} line carries a token without `=` — {part:?}: a recorded value with a space in it would split into tokens this parse silently loses, so the line is refused rather than truncated"))
            })
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    fn flags_number(row: &[(String, String)], key: &str) -> String {
        row.iter()
            .find(|(name, _)| name == key)
            .unwrap_or_else(|| panic!("the flags row carries no {key}"))
            .1
            .clone()
    }

    /// The stored row the startup path reads, which the production mapping
    /// (`region_info_model_for` over `RegionInfoModel::new`) builds its model
    /// from.
    async fn reopen_row(connection: &str, region: Uuid) -> ferroan_scene::RegionSettings {
        let source = open_region_settings(connection, region, ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        let SettingsSource::Row(Some(row)) = source else {
            panic!("the reopened store has no row");
        };
        *row
    }

    /// One open viewer attached to a frame, the arrangement the row-less
    /// write test reads the fan-out through.
    async fn attach_open_viewer(
        frame: &TerrainFrame,
        viewer: Uuid,
        first: &str,
        last: &str,
    ) -> Arc<ferroan_scene::terse::ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: first.to_owned(),
                last_name: last.to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(viewer, link).unwrap().wait().await.unwrap();
        feed
    }

    /// The one `RegionInfo` packet a feed's queue holds.
    fn take_one_region_info(
        feed: &ferroan_scene::terse::ViewerFeed,
    ) -> ferroan_protocol::msgs::RegionInfo {
        let queued: Vec<ferroan_protocol::msgs::RegionInfo> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::RegionInfo(info) => Some(*info),
                _ => None,
            })
            .collect();
        assert_eq!(queued.len(), 1, "the fan-out queued one packet");
        queued.into_iter().next().unwrap()
    }

    /// A fresh region over `connection`: the startup path again — the stored
    /// row, the model over it through the production mapping
    /// (`crate::settings::region_info_model_for`, the call the binary's own
    /// startup runs), installed before a viewer attaches — and the fan-out
    /// that viewer receives. This is what "the viewer sees" means after a
    /// reopen: the same `send_region_info_to_all` the write worker runs, over
    /// a model the reopened store built.
    ///
    /// The config is the test mod's own, built identically at both install
    /// sites, and no estate row — the case a region without one starts from.
    /// The fixture comparisons cover the fields the store moves (the flags
    /// word, the access level, the agent limit, the bonus, the water and
    /// terrain numbers and the estate fields); the config's own texts are not
    /// among them, and Q616a's binary test reads the mapping's name and
    /// capacity arguments off the region config.
    async fn reopen_fanout(
        connection: &str,
        region: Uuid,
        viewer: Uuid,
    ) -> ferroan_protocol::msgs::RegionInfo {
        let frame = present_frame(Uuid::from_u128(AGENT)).await;
        let row = reopen_row(connection, region).await;
        let config = test_config(Uuid::from_u128(AGENT));
        let model = crate::settings::region_info_model_for(&config, Some(&row), None);
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let feed = attach_open_viewer(&frame, viewer, "Re", "Open").await;
        frame
            .send_region_info_to_all()
            .unwrap()
            .wait()
            .await
            .unwrap();
        take_one_region_info(&feed)
    }

    /// Q717, the first direction: a viewer region-info write through the real
    /// cap, the store it leaves, and the same store reopened. The pin's own
    /// loader reads the row the write left and sees the write's ten values; a
    /// fresh region over the same store rebuilds the model from that row and
    /// its fan-out carries the block the write's own fan-out carried, field
    /// for field; and the pin's `flags cap_write_alt` line — its
    /// `HandleRegionInfoRequest` run over the same values — is that block.
    ///
    /// The write is the fixture's `cap full` map's ten keys with the agent
    /// limit at 55, off the fresh default's 40, so a save that dropped the
    /// key reddens the dump and packet compares instead of matching the
    /// default row a dropped write leaves behind; the flags line is measured
    /// from the same values. A save that dropped a key, a model rebuild that
    /// lost one, or a flags port that read the wrong field fails one of the
    /// three compares.
    #[tokio::test]
    async fn regionwrite_reopen_viewer_write_pin_reads_the_same_flags() {
        let Some(dll) = reopen_gate() else {
            return;
        };
        // The runner's proof reads this: a skipped test is green, and only
        // this line says the sequence ran.
        println!("regionwrite reopen: the viewer write ran");
        let pin = ferroan_db::TRANQUILLITY_REVISION;
        let (dir, connection) = scratch_store("reopen-a");
        let db = ferroan_db::sqlite_filename(&connection)
            .unwrap()
            .display()
            .to_string();
        let region = stored_region();
        let id = region.as_hyphenated().to_string();
        let rig = rig(Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }))
        .await;

        // The startup install, in the production order: the row — SQLite
        // initialises the missing one — then the model over it through the
        // production mapping, `region_info_model_for`, the binary's own
        // startup call.
        let row = reopen_row(&connection, region).await;
        let config = test_config(Uuid::from_u128(AGENT));
        let model = crate::settings::region_info_model_for(&config, Some(&row), None);
        rig.frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let viewer = Uuid::from_u128(82);
        let feed = attach_open_viewer(&rig.frame, viewer, "Write", "One").await;

        // The viewer write: the `cap full` map's ten keys in the source's
        // order (EstateManagementModule.cs 580-627), the agent limit at 55 —
        // off the fresh default's 40, so a save that dropped it reddens the
        // dump and packet compares below.
        let map = map_of(&[
            ("block_terraform", Llsd::Boolean(true)),
            ("block_fly", Llsd::Boolean(true)),
            ("allow_damage", Llsd::Boolean(true)),
            ("allow_land_resell", Llsd::Boolean(false)),
            ("agent_limit", Llsd::Integer(55)),
            ("prim_bonus", Llsd::Real(1.5)),
            ("sim_access", Llsd::Integer(20)),
            ("restrict_pushobject", Llsd::Boolean(true)),
            ("allow_parcel_changes", Llsd::Boolean(true)),
            ("block_parcel_search", Llsd::Boolean(true)),
        ]);
        let answer = rig
            .caps
            .handle(exchange("POST", to_xml(&Llsd::Map(map))))
            .await;
        assert_eq!(answer.status, StatusCode::OK);

        // The write's own fan-out: the packet the open viewer holds.
        let before = take_one_region_info(&feed);

        // The pin reopens the same store: its own loader reads the row the
        // write left, and sees the write (the `cap full` map's ten keys with
        // the agent limit at 55).
        let dump = reopen_dump(&dll, "settings-read", &db, &id, pin);
        assert_eq!(dump["block_terraform"].as_bool(), Some(true));
        assert_eq!(dump["block_fly"].as_bool(), Some(true));
        assert_eq!(dump["allow_damage"].as_bool(), Some(true));
        assert_eq!(dump["allow_land_resell"].as_bool(), Some(false));
        assert_eq!(dump["restrict_pushing"].as_bool(), Some(true));
        assert_eq!(dump["allow_land_join_divide"].as_bool(), Some(true));
        assert_eq!(dump["block_show_in_search"].as_bool(), Some(true));
        assert_eq!(dump["agent_limit"].as_i64(), Some(55));
        assert_eq!(dump["object_bonus"].as_f64(), Some(1.5));
        assert_eq!(dump["maturity"].as_i64(), Some(1));
        // The columns the write does not move stay as the default row holds
        // them: the pin reads the water and the fresh flags back unchanged.
        assert_eq!(dump["water_height"].as_f64(), Some(20.0));
        assert_eq!(dump["sandbox"].as_bool(), Some(false));
        assert_eq!(dump["casino"].as_bool(), Some(false));
        assert_eq!(dump["god_block_search"].as_bool(), Some(false));

        // The reopen: a fresh region over the same store, the startup path
        // again, and the fan-out a viewer of it receives.
        let after = reopen_fanout(&connection, region, viewer).await;

        // The viewer sees the same region flags: the reopened packet is the
        // write's own packet, field for field.
        assert_eq!(before, after, "the reopened region sends a different block");

        // And the pin's block for those values is that block: the
        // `flags cap_write_alt` line, its `HandleRegionInfoRequest` run over
        // the same ten fields on the pin's scene.
        let flags = flags_row("cap_write_alt");
        let region_flags: u32 = flags_number(&flags, "regionFlags").parse().unwrap();
        let sim_access: u8 = flags_number(&flags, "simAccess").parse().unwrap();
        // Both agent fields read `maxAgents`: the pin casts `args.maxAgents`
        // into the block's `MaxAgents` (LLClientView.cs 6643) and into
        // `RegionInfo2`'s `MaxAgents32` (6662); `AgentCapacity` lands in
        // `HardMaxAgents` (6660), which the region config's own test reads
        // (`the_region_info_model_takes_the_config_s_own_capacities`).
        let max_agents: u8 = flags_number(&flags, "maxAgents").parse().unwrap();
        let max_agents32: u32 = flags_number(&flags, "maxAgents").parse().unwrap();
        let object_bonus: f32 = flags_number(&flags, "objectBonusFactor").parse().unwrap();
        let water_height: f32 = flags_number(&flags, "waterHeight").parse().unwrap();
        let terrain_raise: f32 = flags_number(&flags, "terrainRaiseLimit").parse().unwrap();
        let terrain_lower: f32 = flags_number(&flags, "terrainLowerLimit").parse().unwrap();
        // The estate fields the block carries, from the fresh estate settings
        // both sides start from (EstateSettings.cs 45-242).
        let estate_id: u32 = flags_number(&flags, "estateID").parse().unwrap();
        let parent_estate_id: u32 = flags_number(&flags, "parentEstateID").parse().unwrap();
        let price_per_meter: i32 = flags_number(&flags, "pricePerMeter").parse().unwrap();
        let redirect_x: i32 = flags_number(&flags, "redirectGridX").parse().unwrap();
        let redirect_y: i32 = flags_number(&flags, "redirectGridY").parse().unwrap();
        let billable: f32 = flags_number(&flags, "billableFactor").parse().unwrap();
        assert_eq!(
            after.region_info.region_flags, region_flags,
            "the flags word"
        );
        assert_eq!(after.region_info.sim_access, sim_access);
        assert_eq!(after.region_info.max_agents, max_agents);
        assert_eq!(after.region_info2.max_agents32, max_agents32);
        assert_eq!(after.region_info.object_bonus_factor, object_bonus);
        assert_eq!(after.region_info.water_height, water_height);
        assert_eq!(after.region_info.terrain_raise_limit, terrain_raise);
        assert_eq!(after.region_info.terrain_lower_limit, terrain_lower);
        assert_eq!(after.region_info.estate_id, estate_id);
        assert_eq!(after.region_info.parent_estate_id, parent_estate_id);
        assert_eq!(after.region_info.price_per_meter, price_per_meter);
        assert_eq!(after.region_info.redirect_grid_x, redirect_x);
        assert_eq!(after.region_info.redirect_grid_y, redirect_y);
        assert_eq!(after.region_info.billable_factor, billable);
        drop(dir);
    }

    /// Q717, the reverse direction: the pin writes its own settings decoy
    /// through its own `StoreRegionSettings`, Ferroan reopens the same store,
    /// and a viewer of the reopened region sees the decoy's block — the
    /// fields the pin's loader reads back and the pin's `flags reopen_decoy`
    /// line carries for them. The decoy is every settable field off the fresh
    /// defaults (the Q225 writer's own), maturity 18 mapping to access level
    /// 0, so a row Ferroan's reader or model misread fails here.
    #[tokio::test]
    async fn regionwrite_reopen_pin_written_row_viewer_sees_the_same_flags() {
        let Some(dll) = reopen_gate() else {
            return;
        };
        println!("regionwrite reopen: the pin-written row ran");
        let pin = ferroan_db::TRANQUILLITY_REVISION;
        let (dir, connection) = scratch_store("reopen-b");
        let db = ferroan_db::sqlite_filename(&connection)
            .unwrap()
            .display()
            .to_string();
        let region = Uuid::from_u128(REOPEN_DECOY_REGION);
        let id = region.as_hyphenated().to_string();

        // The pin stores its decoy, then reads the row back through its own
        // loader: the dump is the object a viewer's region holds.
        let _stored = reopen_dump(&dll, "settings-store", &db, &id, pin);
        let dump = reopen_dump(&dll, "settings-read", &db, &id, pin);

        // Ferroan's reader sees the same row: every field the packet carries.
        let row = reopen_row(&connection, region).await;
        assert_eq!(
            row.block_terraform,
            dump["block_terraform"].as_bool().unwrap()
        );
        assert_eq!(row.block_fly, dump["block_fly"].as_bool().unwrap());
        assert_eq!(row.allow_damage, dump["allow_damage"].as_bool().unwrap());
        assert_eq!(
            row.restrict_pushing,
            dump["restrict_pushing"].as_bool().unwrap()
        );
        assert_eq!(
            row.allow_land_resell,
            dump["allow_land_resell"].as_bool().unwrap()
        );
        assert_eq!(
            row.allow_land_join_divide,
            dump["allow_land_join_divide"].as_bool().unwrap()
        );
        assert_eq!(
            row.block_show_in_search,
            dump["block_show_in_search"].as_bool().unwrap()
        );
        assert_eq!(row.sandbox, dump["sandbox"].as_bool().unwrap());
        assert_eq!(row.casino, dump["casino"].as_bool().unwrap());
        assert_eq!(
            row.god_block_search,
            dump["god_block_search"].as_bool().unwrap()
        );
        assert_eq!(
            row.disable_scripts,
            dump["disable_scripts"].as_bool().unwrap()
        );
        assert_eq!(
            row.disable_collisions,
            dump["disable_collisions"].as_bool().unwrap()
        );
        assert_eq!(
            row.disable_physics,
            dump["disable_physics"].as_bool().unwrap()
        );
        assert_eq!(
            row.agent_limit,
            dump["agent_limit"].as_i64().unwrap() as i32
        );
        assert_eq!(row.object_bonus, dump["object_bonus"].as_f64().unwrap());
        assert_eq!(row.maturity, dump["maturity"].as_i64().unwrap() as i32);
        assert_eq!(row.water_height, dump["water_height"].as_f64().unwrap());
        assert_eq!(
            row.terrain_raise_limit,
            dump["terrain_raise_limit"].as_f64().unwrap()
        );
        assert_eq!(
            row.terrain_lower_limit,
            dump["terrain_lower_limit"].as_f64().unwrap()
        );
        // The decoy survived its setters and the round trip (the Q225
        // oracle's own assertion), so these are the decoy's numbers and not
        // clamped or defaulted ones.
        assert_eq!(row.agent_limit, 23);
        assert_eq!(row.maturity, 18);
        assert_eq!(row.water_height, 52.5);

        // The viewer of the reopened region sees the decoy's block.
        let packet = reopen_fanout(&connection, region, Uuid::from_u128(83)).await;
        let flags = flags_row("reopen_decoy");
        let region_flags: u32 = flags_number(&flags, "regionFlags").parse().unwrap();
        let sim_access: u8 = flags_number(&flags, "simAccess").parse().unwrap();
        let max_agents: u8 = flags_number(&flags, "maxAgents").parse().unwrap();
        let object_bonus: f32 = flags_number(&flags, "objectBonusFactor").parse().unwrap();
        let water_height: f32 = flags_number(&flags, "waterHeight").parse().unwrap();
        let terrain_raise: f32 = flags_number(&flags, "terrainRaiseLimit").parse().unwrap();
        let terrain_lower: f32 = flags_number(&flags, "terrainLowerLimit").parse().unwrap();
        let estate_id: u32 = flags_number(&flags, "estateID").parse().unwrap();
        let parent_estate_id: u32 = flags_number(&flags, "parentEstateID").parse().unwrap();
        assert_eq!(
            packet.region_info.region_flags, region_flags,
            "the flags word"
        );
        assert_eq!(
            packet.region_info.sim_access, sim_access,
            "maturity 18 is access level 0"
        );
        assert_eq!(packet.region_info.max_agents, max_agents);
        assert_eq!(packet.region_info.object_bonus_factor, object_bonus);
        assert_eq!(packet.region_info.water_height, water_height);
        assert_eq!(packet.region_info.terrain_raise_limit, terrain_raise);
        assert_eq!(packet.region_info.terrain_lower_limit, terrain_lower);
        assert_eq!(packet.region_info.estate_id, estate_id);
        assert_eq!(packet.region_info.parent_estate_id, parent_estate_id);
        drop(dir);
    }

    /// A copy of the C#-written settings store, and the connection string that
    /// opens it. [`scratch_store`] copies `fixtures/db/sqlite/RegionStore.db`,
    /// whose `regionsettings` table is empty, so a save against that file is the
    /// pin's "no row for this region" skip and says nothing about a column; this
    /// one copies `fixtures/regionstore/settings.db`, the file
    /// `cargo xtask regionstore settings` writes, whose single row is the one
    /// `settings.json` records.
    fn csharp_settings_db(name: &str) -> (ferroan_testkit::TempDir, String) {
        let dir = ferroan_testkit::TempDir::new(&format!("ferroan-region-info-write-{name}"));
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        (dir, format!("Data Source={};Version=3", path.display()))
    }

    /// An OAR load's telehub save moves the column the pin names and every other
    /// column of the row the store already holds (Q219b). The pin's fix-up
    /// inside `LoadObjects` is the assignment and the `Save()` that follows it —
    /// `scene.RegionInfo.RegionSettings.TelehubObject = sceneObject.UUID;` and
    /// `scene.RegionInfo.RegionSettings.Save();` (`ArchiveReadRequest.cs`
    /// 774-775 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — and that
    /// `Save()` persists the whole in-memory `RegionSettings`, so this leg's
    /// read-modify-write owes a C# reader that same row back with the one cell
    /// the pin assigns changed and nothing else — except the three inert sun
    /// properties, whose pin getters are constants, which the pin's own
    /// `Save()` writes over whatever a legacy row kept (the substitution is
    /// accounted for at the assertion below and is Q803's, measured there).
    ///
    /// The row is `fixtures/regionstore/settings.db` copied per test and every
    /// expected value below is the pin's own read of it:
    /// `fixtures/regionstore/settings.json`, which `cargo xtask regionstore
    /// settings` wrote from the pin's `SQLiteSimulationData` loader, opened
    /// through `include_str!` and not transcribed. The telehub the load assigns
    /// is a uuid the row carries nowhere, so an arm that wrote another column,
    /// or one that left the row alone, reddens here rather than passing on a
    /// value the row already held.
    ///
    /// This calls the arm and not the worker because the variant's only
    /// production caller is an OAR load's `SaveSettings` event
    /// (`ferroan-scene`'s `frame/oar_objects.rs` 489-491), whose rig lives in that
    /// crate, and the settings queue's transport is Q803's, proved end to end
    /// over this same fixture in `tests/environment_door.rs`. What no test
    /// anywhere else reaches is this arm's own column choice.
    #[tokio::test]
    async fn an_oar_telehub_save_stores_that_column_and_leaves_the_rest() {
        let (_dir, connection) = csharp_settings_db("q219b-telehub");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let dump: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/regionstore/settings.json"))
                .expect("the pin's own read of the store parses");
        let region = stored_region().hyphenated().to_string();
        assert_eq!(
            dump["region"].as_str(),
            Some(region.as_str()),
            "the dump is the pin's read of the region under test"
        );

        let telehub =
            Uuid::parse_str("9a9a9a9a-0000-4000-8000-000000000219").expect("the literal parses");
        let recorded = Uuid::parse_str(dump["telehub_object"].as_str().expect("a uuid"))
            .expect("the recorded telehub parses");
        assert_ne!(telehub, recorded, "the load's telehub is not the row's own");

        // The row before, against the pin's read of it. The equality at the end
        // is then about the pin's row and not about Ferroan's reading of one,
        // and the eight fields are the ones the recording names in the shape
        // this crate reads them.
        let before = reopen_row(&connection, stored_region()).await;
        assert_eq!(before.telehub_object, recorded);
        assert_eq!(
            before.use_estate_sun,
            dump["use_estate_sun"].as_bool().expect("a bool")
        );
        assert_eq!(
            before.block_terraform,
            dump["block_terraform"].as_bool().expect("a bool")
        );
        assert_eq!(
            before.maturity,
            dump["maturity"].as_i64().expect("an integer") as i32
        );
        assert_eq!(
            before.agent_limit,
            dump["agent_limit"].as_i64().expect("an integer") as i32
        );
        assert_eq!(
            before.object_bonus,
            dump["object_bonus"].as_f64().expect("a number")
        );
        assert_eq!(
            before.water_height,
            dump["water_height"].as_f64().expect("a number")
        );
        assert_eq!(
            before.covenant,
            Uuid::parse_str(dump["covenant"].as_str().expect("a uuid"))
                .expect("the recorded covenant parses")
        );
        assert_eq!(
            before.covenant_datetime,
            dump["covenant_datetime"].as_i64().expect("an integer") as i32
        );

        assert!(
            write_settings_save_job(
                Some(&store),
                stored_region(),
                ferroan_scene::SettingsSave::Telehub(telehub),
            )
            .await
            .is_ok(),
            "the save stored the row"
        );

        let after = reopen_row(&connection, stored_region()).await;
        assert_eq!(after.telehub_object, telehub, "the column the pin assigns");

        // The row the pin's `Save()` writes back is not the row it read, in
        // three fields. `SunVector`, `FixedSun` and `SunPosition` are inert
        // properties there — each getter is a constant and each setter is an
        // empty body (`RegionSettings.cs` 377-381, 397-401 and 403-407) — so a
        // `Save()` that persists the whole in-memory `RegionSettings` stores
        // the pin's own values for those three whatever the legacy columns
        // held. `prepared` in `ferroan-scene`'s `settings.rs` 488-490 makes
        // the same substitution on every settings store. This fixture's row
        // carries the legacy sun cells (`sun_vector_column` and
        // `sun_position_column` in the dump are non-zero, and
        // `fixed_sun_column` is true), so the save moves them; Q803's
        // `the_save_writes_the_pins_sun_constants_and_leaves_the_rest_of_the_row`
        // measures that substitution for the sun arm. `fixed_sun` shows no
        // difference here only because the loader already reports the
        // property's constant rather than the column, so it is set below
        // rather than left to the fixture. Everything else in the row is the
        // row it went in as.
        let mut rest = before;
        rest.telehub_object = telehub;
        rest.sun_vector = [0.0; 3];
        rest.fixed_sun = false;
        rest.sun_position = 0.0;
        assert_eq!(
            after, rest,
            "the telehub cell, the pin's three inert constants and nothing else moved"
        );
    }

    /// The two columns the telehub's stored row carries, read off the pin's own
    /// dump and not transcribed: `fixtures/regionstore/settings.json`, which
    /// `cargo xtask regionstore settings` wrote at the revision the file records
    /// in its own `pin` key, for the region [`stored_region`] names. Its
    /// telehub is `7e1e0000-0000-4000-8000-0000000000b1` and its list holds two
    /// spawn points in insertion order, so a leg that wrote one column and not
    /// the other reddens below rather than passing on a value the row already
    /// held.
    fn stored_telehub() -> (Uuid, Vec<ferroan_scene::SpawnPoint>) {
        let dump: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/regionstore/settings.json"))
                .expect("the pin's own read of the store parses");
        let object = Uuid::parse_str(dump["telehub_object"].as_str().expect("a uuid"))
            .expect("the recorded telehub parses");
        let spawn_points = dump["spawn_points"]
            .as_array()
            .expect("an array of spawn points")
            .iter()
            .map(|row| ferroan_scene::SpawnPoint {
                yaw: row["yaw"].as_f64().expect("a number") as f32,
                pitch: row["pitch"].as_f64().expect("a number") as f32,
                distance: row["distance"].as_f64().expect("a number") as f32,
            })
            .collect();
        (object, spawn_points)
    }

    /// A frame holding the two columns the stored row carries, installed the way
    /// the region installs them at startup: [`TerrainFrame::set_telehub_object`]
    /// and then [`TerrainFrame::set_telehub_spawn_points`], two requests because
    /// the first is Q658b's (`scene_telehub.rs` 126-132).
    async fn installed_telehub_frame(
        object: Uuid,
        spawn_points: &[ferroan_scene::SpawnPoint],
    ) -> TerrainFrame {
        let frame = TerrainFrame::start_without_map().expect("a frame starts without a heightmap");
        frame
            .set_telehub_object(object)
            .expect("the frame takes the request")
            .wait()
            .await
            .expect("the object installed");
        frame
            .set_telehub_spawn_points(spawn_points.to_vec())
            .expect("the frame takes the request")
            .wait()
            .await
            .expect("the list installed");
        frame
    }

    /// The store leg of the (260) telehub write (Q743): the two columns
    /// `TelehubManager`'s four methods assign before the one `Save()` each ends
    /// with (`TelehubManager.cs` 53, 64, 80 and 90) travel together, and a
    /// command with nothing to save stores nothing.
    ///
    /// This drives [`write_telehub_job`] and not the worker, for the reason the
    /// OAR save test above gives about its own arm: the variant's production
    /// caller is the region's write queue, whose transport and bound
    /// `telehub.rs`'s three tests carry, and what no test elsewhere reaches is
    /// this leg's own column choice. The command's frame half is `ferroan-scene`'s
    /// and `frame/tests/telehub_replay.rs` records it, so the refusal below is
    /// witnessed as what the store does with it and not as a reason.
    ///
    /// `case "delete"` (1592-1595) on a region that has a telehub is the one
    /// command that reaches the save with both columns changing: `Disconnect`
    /// nils the object and clears the list (62-64) and then saves, so the stored
    /// row must come back with the nil and the empty list and with nothing else
    /// moved. A leg that wrote `TelehubObject` alone would leave the fixture's
    /// two spawn rows in the store, and one that wrote the list alone would
    /// leave the telehub connected.
    #[tokio::test]
    async fn a_telehub_delete_stores_both_columns_and_nothing_else() {
        let (_dir, connection) = csharp_settings_db("q743-telehub-delete");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let (object, spawn_points) = stored_telehub();
        let region = stored_region();

        // The row before, against the pin's read of it.
        let before = reopen_row(&connection, region).await;
        assert_eq!(before.telehub_object, object, "the fixture's own telehub");
        assert_eq!(before.spawn_points, spawn_points, "the fixture's own list");

        let frame = installed_telehub_frame(object, &spawn_points).await;
        write_telehub_job(
            &frame,
            &ferroan_scene::telehub::TelehubInput {
                agent: Uuid::from_u128(0x743_0002),
                command: ferroan_scene::telehub::TelehubCommand::Delete,
                param1: 0,
            },
            Some(&store),
            region,
        )
        .await
        .expect("the job stored the row");

        let after = reopen_row(&connection, region).await;
        assert_eq!(
            after.telehub_object,
            Uuid::nil(),
            "`Disconnect` nils `TelehubObject` (62)"
        );
        assert!(
            after.spawn_points.is_empty(),
            "`Disconnect` clears `l_SpawnPoints` (63): {:?}",
            after.spawn_points
        );

        // Nothing else in the row moved, except the three inert sun properties
        // `prepared` substitutes on every settings store (`settings.rs` 488-490,
        // measured by Q803 and accounted for the same way in the OAR save test
        // above).
        let mut rest = before;
        rest.telehub_object = Uuid::nil();
        rest.spawn_points = Vec::new();
        rest.sun_vector = [0.0; 3];
        rest.fixed_sun = false;
        rest.sun_position = 0.0;
        assert_eq!(
            after, rest,
            "the two telehub columns, the pin's three inert constants and nothing else moved"
        );
    }

    /// **A command with nothing to save leaves the stored row alone.** Two of the
    /// pin's refusals reach [`write_telehub_job`] with no `Save()` behind them:
    /// `info ui`, whose case (1579-1580) mutates nothing and runs to the reply at
    /// 1614, and a `spawnpoint remove` whose index the pin's unchecked `RemoveAt`
    /// (`RegionSettings.cs` 503) would have thrown on — here
    /// `TelehubStop::SpawnPointIndex`, which stops the save as the exception
    /// stops the pin's. A part the scene does not hold takes the same branch, and
    /// `frame/tests/telehub_replay.rs` records which refusal each word is.
    ///
    /// The row is the pin's own and carries a telehub and two spawn points, and
    /// the state installed above it is deliberately **not** the row's, so "nothing
    /// was written" is a whole-row equality between two values that differ rather
    /// than a comparison of a value with itself: a leg that saved on a refusal
    /// moves the row to what is installed and reddens here on both columns.
    #[tokio::test]
    async fn a_telehub_command_with_nothing_to_save_leaves_the_row_alone() {
        use ferroan_scene::telehub::TelehubCommand;

        let (_dir, connection) = csharp_settings_db("q743-telehub-refused");
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let (object, spawn_points) = stored_telehub();
        let region = stored_region();
        let before = reopen_row(&connection, region).await;
        assert_eq!(before.telehub_object, object);
        assert_eq!(before.spawn_points, spawn_points);

        // A telehub and a list the row does not carry, so the installed state is
        // observable in the row if anything writes it. The installed list holds
        // one, so `2` is one past its end and `u32::MAX` is the `(int)` cast at
        // 1607 arriving negative; both are the index the pin's `RemoveAt` (503)
        // throws on.
        let installed = Uuid::from_u128(0x743_0003);
        let installed_spawns = vec![ferroan_scene::SpawnPoint {
            yaw: 1.5,
            pitch: -0.5,
            distance: 4.25,
        }];
        assert_ne!(installed, object, "the install is not the row's own");
        let frame = installed_telehub_frame(installed, &installed_spawns).await;
        for (word, command, param1) in [
            ("info ui", TelehubCommand::InfoUi, 0u32),
            (
                "spawnpoint remove one past the end",
                TelehubCommand::SpawnPointRemove,
                2,
            ),
            (
                "spawnpoint remove the word 0xFFFFFFFF arrives as",
                TelehubCommand::SpawnPointRemove,
                u32::MAX,
            ),
        ] {
            write_telehub_job(
                &frame,
                &ferroan_scene::telehub::TelehubInput {
                    agent: Uuid::from_u128(0x743_0002),
                    command: command.clone(),
                    param1,
                },
                Some(&store),
                region,
            )
            .await
            .unwrap_or_else(|error| panic!("{word}: the job failed: {error}"));
            let after = reopen_row(&connection, region).await;
            assert_eq!(
                after, before,
                "{word}: the pin ran no Save(), so the row is the row it went in as"
            );
        }
    }
}
