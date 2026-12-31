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
// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleTransferRequest 10192-10221, the three sources and the one that
//      runs the gate on its own thread; HandleSimInventoryTransferRequestWithPermsCheck
//      10223-10332, the order of the checks and the silence of every refusal;
//      MakeAssetRequest 13292-13309, which of the four parameter offsets names
//      the asset; AssetReceived 13317-13379, the foreign-server retry, the
//      not-found answer and "Scripts cannot be retrieved by direct request";
//      CalculateNumPackets 13386-13399; SendAsset 3726-3808, the two null
//      refusals, the twenty parameter bytes of source 2 and the chunk loop;
//      SendAssetNotFound 3810-3821; SendTransferAbort 3318-3325; HandleTransferAbort
//      11586-11588, empty at the pin; and MaxTransferBytesPerPacket 347)
//   Source/OpenSim.Framework/AssetRequestToClient.cs (40-59, the fields the
//     answer reads: AssetRequestSource, RequestAssetID, NumPackets, Params)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (CanGetAgentInventoryItem 1343-1389, the viewer's own inventory's gate)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditScript 1421-1433, CanEditNotecard 1443-1518, CanViewScript
//      2083-2164 and CanViewNotecard 2174-2231, whose user-inventory branches
//      the first gate reaches; GetObjectPermissions 933-985 and
//      GetObjectItemPermissions 1042-1068, which ObjectAction already ports)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (BypassPermissions 222, CanViewScript 644, CanViewNotecard 658,
//      CanEditScript 675-687 and CanEditNotecard 689-701, the empty event loop
//      each gate runs through and answers true when nothing is subscribed)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   and, for the four packet classes and the SourceType enum, which are not in
//   that tree but in the UtopiaSkye.OpenMetaverse 1.2.9 package its
//   Directory.Build.props references,
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//     (TransferRequestPacket, TransferInfoPacket, TransferPacketPacket,
//      TransferAbortPacket, SourceType, UUID(Byte[], Int32) and
//      Packet.NeedValidateIDs, read by running the package's own functions over
//      a packet rather than out of a decompilation, as Q856 read its two name
//      tables. That probe is what settled three things this row's first reading
//      had wrong: the UUID constructor zero-fills a short array instead of
//      throwing, all four packets answer NeedValidateIDs false, and
//      TransferPacket is the one of the four whose Header.Zerocoded defaults to
//      false and which SendAsset therefore turns on at 3768 and 3801)
// The two byte helpers, the chunk loop and the three answers remain available
// under BSD-3-Clause. They form part of Ferroan's MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The asset transfer's shared half (Q939, P5.117): the job the frame posts
//! when a viewer opens a notecard or a script, what comes back from the region's
//! asset worker, and the three answers the pin cuts.
//!
//! The frame thread does no I/O (D6, D39), so the two reads this row needs —
//! `InventoryAccessModule.CanGetAgentInventoryItem`'s `GetItem` of the viewer's
//! own inventory item, and `MakeAssetRequest`'s `IAssetService.Get` of the asset
//! itself — run in `crates/ferroan-region/src/asset_transfer_drive.rs` and come
//! back as [`TransferFetch`]. Everything here is pure: no lock, no service and
//! no packet on a feed, so a test drives the pin's arithmetic and the pin's
//! three answers without a scene.
//!
//! The pin's own bounds are one constant, `MaxTransferBytesPerPacket` 347, a
//! `private const uint` of 600 that no configuration key moves (the survey of
//! every `.ini`, `.config` and `config-include` file in the tree finds no other
//! spelling of it). [`MAX_TRANSFER_BYTES_PER_PACKET`] is that constant. The two
//! bounds Ferroan adds — how many reads one viewer may hold open and how many
//! bytes it may be sent — have no counterpart in C# and are reported through
//! [`ferroan_diag::TRANSFER_INFLIGHT`] and [`ferroan_diag::TRANSFER_BYTES`].

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ferroan_protocol::msgs;
use tokio::sync::mpsc::{Receiver, error::TryRecvError};
use uuid::Uuid;

/// `LLClientView.MaxTransferBytesPerPacket` (347 at Pin10), the chunk size of
/// the `else` branch of `SendAsset` (3776) and the figure `CalculateNumPackets`
/// divides by (13391). A `TransferPacket`'s `Data` is a `Variable 2` field, so
/// the pin's own wire form would carry more; the chunk loop is what keeps it to
/// 600.
pub const MAX_TRANSFER_BYTES_PER_PACKET: usize = 600;

/// The viewer's `TransferRequest.SourceType`, from the `SourceType` enum of the
/// OpenMetaverse package: `Unknown` 0, `Asset` 2, `SimInventoryItem` 3,
/// `SimEstate` 4. There is no value 1.
pub const SOURCE_ASSET: i32 = 2;
pub const SOURCE_SIM_INVENTORY_ITEM: i32 = 3;
pub const SOURCE_SIM_ESTATE: i32 = 4;

/// `AssetRequestToClient.AssetRequestSource` (`AssetRequestToClient.cs` 50),
/// the byte `SendAsset` branches on at 3744 and 3751 — and the only thing it
/// branches on, because `ChannelType` is the literal 2 at 3741 whichever source
/// asked. `AssetReceived` starts it at `(byte)SourceType.Asset` (13322) and moves
/// it to `SourceType.SimInventoryItem` for that source alone (13357-13362), so
/// the covenant keeps 2 and takes the twenty-byte parameters with a **zero**
/// request id: `requestID` is recomputed for `Asset` and `SimInventoryItem`
/// alone (13353-13362).
pub const REQUEST_SOURCE_ASSET: u8 = 2;
pub const REQUEST_SOURCE_ITEM: u8 = 3;

/// `(sbyte)AssetType.LSLText`, the value `AssetReceived` compares an asset's
/// `Type` against at 13365 and `SendAsset` sign-extends into the answer's
/// parameters at 3748-3749. It is an `i8` here and an `i32` in
/// [`crate::notecard::ASSET_TYPE_LSL_TEXT`], because the two compare
/// different things: this one against `AssetBase.Type`, an `sbyte` off the
/// asset document, and that one against an inventory item's `AssetType`
/// column, an `int` off the inventory service.
pub const ASSET_TYPE_CODE_LSL_TEXT: i8 = 10;

/// The parameter offsets `MakeAssetRequest` (13295-13301) and
/// `HandleSimInventoryTransferRequestWithPermsCheck` (10225-10227) read out of
/// `TransferRequest.TransferInfo.Params`. The pin's `UUID(Byte[], Int32)`
/// constructor takes a **byte offset**, which a round trip over the package's
/// own constructor settles.
pub const PARAMS_TASK: usize = 48;
pub const PARAMS_ITEM: usize = 64;
pub const PARAMS_REQUEST: usize = 80;

/// The depth of the region's transfer queue, shared by every viewer. The two
/// per-viewer bounds below are what the brief's row asks for; this one keeps a
/// region of idle viewers from filling the queue for a busy one, and reports
/// [`ferroan_diag::REGION_TRANSFER_JOBS`] when it is full.
pub const TRANSFER_JOBS: usize = 64;

/// `transfer.inflight`: the reads one viewer may hold open at once, the number
/// bound "per circuit" the row asks for. One viewer is one circuit's login
/// scene, so the count is kept per agent and a viewer that opens eight notecards
/// at once holds the whole of its own allowance and none of another's.
pub const TRANSFER_INFLIGHT: usize = 8;

/// `transfer.bytes`: the bytes of transfer answer one viewer's feed may be
/// carrying at once. The pin has no figure — `IAssetService.Get` is bounded
/// only by the asset service's own document, which `AssetClient` caps at 16 MiB
/// (`crates/ferroan-region/src/remote_asset.rs` 45) — so this is Ferroan's, and
/// it is measured where the size is first known, at the answer, ahead of the
/// chunk loop that would turn it into datagrams. A refusal there costs the
/// viewer nothing: no `TransferInfo` and no chunk has been sent, so the transfer
/// never starts rather than starting and stopping half way.
///
/// **Outstanding, and not spent.** [`crate::AvatarPackets`] charges a chunk's
/// data as it queues the chunk and gives it back as the circuit takes it, so the
/// figure is what that viewer's feed still holds and the room a run took is the
/// room the circuit taking it frees. A session total would not be a stricter
/// version of this bound but a different and wrong one: the circuit drains the
/// feed one packet at a time, so a total never comes down, and 128 reads of
/// 8 KiB spend exactly a MiB on data long since delivered — which refuses the
/// 129th read with silence and every read after it.
///
/// **1 MiB, and the figure is the feed's and not the asset service's.** One
/// `TransferRequest` becomes one [`crate::AvatarPacket::TransferPacket`] entry
/// per chunk, as the pin sends one `OutPacket` per chunk (3769, 3802), so a run
/// is `ceil(bytes / 600)` entries of one viewer's feed and
/// [`crate::MAX_AVATAR_PACKETS`] refuses past 4096. 1 MiB is 1748 of them, 43%
/// of that bound, which leaves the rest of the viewer's avatar traffic room to
/// queue beside a run in flight. The first reading of this row was 4 MiB with the
/// whole run in **one** feed entry, and that pair does not work: the circuit
/// admits a split message against the whole of its reliable window at once
/// (`circuit.rs`'s hold in `take_avatar_packets`, which is all-or-nothing per
/// message) and `MAX_UNACKED` is 256, so a run of 257 chunks or more is held
/// for the life of the connection and takes every packet behind it with it. One
/// entry per chunk is what makes the window's own backpressure the bound.
pub const TRANSFER_BYTES: usize = 1024 * 1024;

/// `UUID(Byte[], offset)`, the OpenMetaverse constructor
/// `MakeAssetRequest` (13297-13298), `HandleSimInventoryTransferRequestWithPermsCheck`
/// (10225-10227) and `AssetReceived` (13355, 13359) all read their ids through.
///
/// **It never throws.** This row's first reading assumed it did, on the strength
/// of the `IndexOutOfRangeException` a `byte[]` read out of range would raise,
/// and a probe over the package's own 1.2.9 constructor overturned it: the
/// constructor copies `min(16, data.Length - offset)` bytes and zero-fills the
/// rest, so a short array answers a UUID whose missing tail is zero and an
/// offset past the end answers `UUID.Zero`. Measured at the boundary — length 95
/// read at offset 80 gives fifteen bytes and a zero, length 96 read at offset 81
/// gives the same fifteen and a zero, length 0 gives `UUID.Zero` at every offset
/// tried, 0 through 97 — and the constructor is the same one at all three of the
/// offsets this row reads.
///
/// That is a fact about the port and not only about its comments. A
/// `TransferRequest` whose `Params` runs shorter than 96 bytes does not die on
/// the packet thread: it reaches 10237 with a zero or a partial `taskID`, and a
/// zero one sends the request down the **agent** branch at 10315 rather than the
/// prim branch, where `CanGetAgentInventoryItem` looks the zero item id up in the
/// viewer's own inventory and finds nothing. The answer is still silence, but it
/// is the gate's silence and not an exception's, and Ferroan has to walk the same
/// road to get there — a `None` at a short offset would refuse a request the pin
/// admits and then refuses, and would refuse it for a reason the pin does not
/// have.
pub fn uuid_at(params: &[u8], offset: usize) -> Uuid {
    let mut bytes = [0u8; 16];
    if let Some(at) = params.get(offset..) {
        let copied = at.len().min(bytes.len());
        bytes[..copied].copy_from_slice(&at[..copied]);
    }
    Uuid::from_bytes(bytes)
}

/// `CalculateNumPackets` (13386-13399): 0 for null or empty data, 1 for a
/// first chunk of at most 600 bytes, and above that one chunk plus the ceiling
/// of the rest. The pin's own division is `(rest + max - 1) / max` over a
/// `long`, which for the sizes `AssetClient` admits cannot leave `usize`.
pub fn calculate_num_packets(len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let max = MAX_TRANSFER_BYTES_PER_PACKET;
    if len > max {
        let rest = len - max;
        rest.div_ceil(max) + 1
    } else {
        1
    }
}

/// Everything the two reads and the three answers need about one admitted
/// request: `AssetRequestToClient`'s own fields (`AssetRequestToClient.cs`
/// 40-59) plus the agent and the transfer id the answers name.
///
/// The two ids are **not** one field. `MakeAssetRequest` (13295-13301) and
/// `AssetReceived` (13321-13362) each compute an id and they part company on
/// the estate covenant: `MakeAssetRequest` reads `taskID` for `SimEstate` and
/// fetches that, while `AssetReceived` reassigns `requestID` for `Asset` and
/// `SimInventoryItem` alone, so a covenant read carries `UUID.Zero` into
/// `SendAsset` and `SendAsset` writes those sixteen zero bytes at parameter
/// offset 0 (3747). A region serving a covenant therefore answers a request
/// with an asset whose parameters name nothing, which is the pin's own answer
/// and not a mistake this port corrected.
#[derive(Clone, Debug, PartialEq)]
pub struct TransferClaim {
    /// The viewer the request arrived on, whose feed carries the answers and
    /// whose two bounds this counts against.
    pub agent: Uuid,
    /// The **seat generation** this claim was admitted under: the local id of
    /// the seat the scene held for `agent` when the claim was built, or `None`
    /// when it held none. `Request::Attach` writes the seat and
    /// `Request::Remove` takes it, and `LocalIds::allocate` (`frame.rs`
    /// 18450-18457) is a monotonic counter that skips zero and never answers the
    /// same id twice, so a viewer who leaves and comes back carries a different
    /// one.
    ///
    /// **Ferroan's own field, and no answer reads it.** The pin's
    /// `AssetRequestToClient` carries nothing like it, because the pin spawns
    /// each gated read on a thread (10203-10207) and holds no queue a viewer can
    /// leave behind; Ferroan's frame posts the read to the region's worker and
    /// keeps serving (D39), so an answer can land after the seat it was admitted
    /// under is gone. `Scene::transfer_fetched` compares this against the seated
    /// viewer's and drops a mismatch before it releases a slot, charges a byte or
    /// sends, which is what keeps one stale answer from spending the replacement
    /// session's `transfer.inflight` and `transfer.bytes`.
    pub seat: Option<u32>,
    /// `TransferRequestID`: the request's `TransferID`, echoed into every answer
    /// — `SendAsset`'s at 3756, its two chunk loops' at 3765 and 3784, and
    /// `SendAssetNotFound`'s at 3818.
    pub transfer_id: Uuid,
    /// `TransferRequest.TransferInfo.ChannelType`, which `SendTransferAbort`
    /// (3321-3322) copies across and nothing else reads. `SendAsset` does **not**
    /// copy it: it writes the literal 2 at 3741, 3764 and 3783.
    pub channel_type: i32,
    /// The request's own `TransferInfo.SourceType`: `Unknown` 0, `Asset` 2,
    /// `SimInventoryItem` 3, `SimEstate` 4. `AssetReceived`'s one refusal of a
    /// script (13365) tests **this**, not [`Self::source`], so a script named
    /// through the item source is sent and one named through the asset source
    /// is not.
    pub request_source: i32,
    /// `AssetRequestSource` (2 or 3), which decides the answer's parameters.
    /// `AssetReceived` starts it at `(byte)SourceType.Asset` (13322) and moves it
    /// to `SimInventoryItem` for that source alone (13357-13362), so the covenant
    /// keeps 2.
    pub source: u8,
    /// `AssetRequestToClient.RequestAssetID` (13346, 13376), from the `requestID`
    /// 13321 declares and 13355 or 13359 recomputes: the sixteen bytes
    /// `SendAsset` writes at parameter offset 0 for source 2 (3747). Zero for the
    /// covenant, and for an unknown source.
    pub request_asset: Uuid,
    /// `MakeAssetRequest`'s `requestID` (13295-13301): the id the read asks
    /// the asset service for. Equal to [`Self::request_asset`] for `Asset` and
    /// `SimInventoryItem`, and the **covenant** for `SimEstate`, where
    /// `request_asset` stays zero.
    pub fetch_asset: Uuid,
    /// `AssetRequestToClient.Params`, the request's own `TransferInfo.Params`
    /// (13345, 13375). `SendAsset` echoes it for source 3 (3753) and
    /// `SendAssetNotFound` echoes it for every source (3816).
    pub params: Vec<u8>,
}

impl TransferClaim {
    /// `SendAssetNotFound` (3810-3821): the parameters of the answer, which are
    /// the request's own **whatever the source** — 3816 assigns `req.Params`
    /// unconditionally and `SendAssetNotFound` never reads `AssetRequestSource`,
    /// so the twenty-byte block 3746-3749 builds is `SendAsset`'s alone.
    pub fn not_found_params(&self) -> Vec<u8> {
        self.params.clone()
    }

    /// `SendAsset`'s parameters (3744-3754) for an asset of `asset_type`.
    pub fn answer_params(&self, asset_type: i8) -> Vec<u8> {
        if self.source == REQUEST_SOURCE_ITEM {
            return self.params.clone();
        }
        let mut params = Vec::with_capacity(20);
        params.extend_from_slice(self.request_asset.as_bytes());
        // `Utils.IntToBytes(assType)` over `(int)AssetBase.Type`, an `sbyte`
        // sign-extended into an `int`: four little-endian bytes.
        params.extend_from_slice(&i32::from(asset_type).to_le_bytes());
        params
    }
}

/// One read the frame admitted and the region's worker has not answered yet.
#[derive(Clone, Debug)]
pub enum TransferJob {
    /// `CanGetAgentInventoryItem`'s own read (`InventoryAccessModule.cs`
    /// 1345): the viewer's own inventory item, which the frame holds no copy of
    /// and whose type and permissions decide the gate.
    Item { claim: TransferClaim, item: Uuid },
    /// `MakeAssetRequest`'s read (13307): `IAssetService.Get`.
    Asset { claim: TransferClaim },
}

/// The queue the frame's admitted reads travel on, mirroring
/// [`crate::notecard::NotecardInbox`]: the region's transfer worker takes the
/// receiver once and runs each admitted job off the frame, freeing its
/// `region.transfer-jobs` slot as it goes.
///
/// The pin has no queue. `MakeAssetRequest` calls `m_assetService.Get` from the
/// packet thread and hands the result to `Util.FireAndForget`'s callback
/// (13306-13307), and the inventory read at 1345 runs on the thread
/// `HandleTransferRequest` spawned at 10203; both are blocking service calls
/// that off the frame in the pin only because the pin's frame is not a thread.
/// Ferroan's frame owns the scene state and answers every scene call on its own
/// loop (D6, D39), so both reads go to a worker and the answer comes back
/// through [`crate::TerrainFrame::transfer_fetched`] the way Q375's notecard
/// fetch does. The cost the hop adds is that a request the pin would answer
/// from the asset cache a few microseconds later arrives a frame or two later
/// here; the pin's own `AssetCache` has no Ferroan counterpart on this path,
/// because `IAssetService.Get` is the only read `MakeAssetRequest` makes and
/// Ferroan's `AssetClient` asks the service every time.
pub struct TransferInbox {
    rx: Receiver<TransferJob>,
    waiting: Arc<AtomicUsize>,
}

impl TransferInbox {
    /// Pair a receiver with the counter the frame reserves against.
    pub fn new(rx: Receiver<TransferJob>, waiting: Arc<AtomicUsize>) -> Self {
        Self { rx, waiting }
    }

    /// Take the next job, freeing its slot when one arrives. `None` once the
    /// channel is closed and drained.
    pub async fn recv(&mut self) -> Option<TransferJob> {
        let job = self.rx.recv().await?;
        self.free_slot();
        Some(job)
    }

    /// The non-blocking [`Self::recv`].
    pub fn try_recv(&mut self) -> Result<TransferJob, TryRecvError> {
        match self.rx.try_recv() {
            Ok(job) => {
                self.free_slot();
                Ok(job)
            }
            Err(error) => Err(error),
        }
    }

    fn free_slot(&self) {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What the worker fetched. Both arms carry the pin's null: `Ok(None)` from the
/// asset client is `World.AssetService.Get` answering null, and so is a
/// transport failure the client collapses into one, as the pin's caught
/// exception does.
#[derive(Clone, Debug)]
pub enum TransferFetch {
    /// `GetItem(agentId, itemID)` (1345), or the null the library fallback
    /// would not answer either.
    Item(Option<TransferItem>),
    /// `IAssetService.Get` (13307). `None` is the service's null, which
    /// `AssetReceived` answers with `SendAssetNotFound` (13337-13350). The
    /// foreign-server retry between the null and the answer (13328-13335) has no
    /// Ferroan counterpart and none is wanted: `InventoryAccessModule` is the
    /// module the region installs, and its `IsForeignUser` (1392-1396) answers
    /// `false` with an empty URL unconditionally, so the retry does not run in
    /// the pin either and a region serving one grid holds no user asset servers
    /// to retry against.
    Asset(Option<TransferAsset>),
}

/// The columns of the inventory item the gate reads, from both sides of the
/// transfer: the type that picks the branch, the asset id the packet's request
/// must name, and the four permission columns [`crate::object_permissions`]
/// tests.
///
/// Which of them decides depends on the branch, and the two branches read
/// different sets. `CanGetAgentInventoryItem` (`InventoryAccessModule.cs`
/// 1358-1385) asks only for the type, then `CanViewScript`/`CanViewNotecard`
/// over an item it reads with `GetItem(agentId, itemID)` — so owner, group and
/// both permission masks are all live there. The object branch's five inline
/// checks (10272-10312) read `tii.OwnerID`, `tii.CurrentPermissions` and
/// `tii.AssetID` and nothing else; the group path inside `CanEditNotecard`
/// (1491-1510) reaches for `ti.GroupID` and `ti.GroupPermissions`, which is
/// why those two are here too rather than left to the prim's own columns.
/// `InventoryItemBase`'s other columns never reach this row.
#[derive(Clone, Debug, PartialEq)]
pub struct TransferItem {
    pub asset_type: i32,
    pub asset_id: Uuid,
    pub owner_id: Uuid,
    pub current_permissions: u32,
    pub group_id: Uuid,
    pub group_permissions: u32,
    /// Whether the row came from the region's library and not from the viewer's
    /// own inventory (Q939).
    ///
    /// `CanGetAgentInventoryItem` (`InventoryAccessModule.cs` 1345-1356 at Pin10)
    /// reads the user inventory first and searches the library on a null:
    ///
    /// ```csharp
    /// InventoryItemBase assetRequestItem = GetItem(remoteClient.AgentId, itemID);
    /// if (assetRequestItem is null)
    /// {
    ///     ILibraryService lib = m_Scene.RequestModuleInterface<ILibraryService>();
    ///     if (lib is not null)
    ///         assetRequestItem = lib.LibraryRootFolder.FindItem(itemID);
    ///     if (assetRequestItem is null)
    ///         return false;
    /// }
    /// ```
    ///
    /// The two stores are not interchangeable once found, because both view gates
    /// re-read the same way and answer a library row before they read any
    /// permission: `CanViewScript` 2096-2102 and `CanViewNotecard` 2187-2193 each
    /// run `if (assetRequestItem == null && LibraryRootFolder != null)` and then
    /// `if (assetRequestItem is not null) // Implicitly readable  return true;`.
    /// A library notecard or script is therefore readable by anyone who can name
    /// it, whatever its `CurrentPermissions` say, and the four permission columns
    /// above go unread for it.
    ///
    /// The asset-id comparison at 1379-1386 is **not** waived: it runs after both
    /// gates and reads `assetRequestItem.AssetID` either way, so a library row
    /// whose asset is not the one the packet named is refused with the pin's own
    /// log line. `true` is thus a fact about the view gate alone, and the worker
    /// sets it from which of the two stores answered.
    pub library: bool,
}

/// One fetched asset. `data` is `None` where the document's `<Data>` carried
/// `i:nil="true"`: `SendAsset` refuses that at 3734-3738 with a log line and no
/// packet, while an asset whose data is present and empty takes the
/// `NumPackets == 0` path and answers `TransferInfo` alone (3760, 13389).
#[derive(Clone, Debug, PartialEq)]
pub struct TransferAsset {
    /// `AssetBase.Type`, the `sbyte` `SendAsset` writes at parameter offset 16
    /// (3749) and `AssetReceived` compares against `AssetType.LSLText`
    /// (13365).
    pub type_code: i8,
    pub data: Option<Vec<u8>>,
}

/// What `SendAsset` (3726-3808) makes of one fetched asset.
#[derive(Clone, Debug, PartialEq)]
pub enum AssetAnswer {
    /// 3728-3738: `AssetInf` null, or `AssetInf.Data` null. Both log and send
    /// nothing; the first cannot reach here, `AssetReceived` having answered
    /// the null asset with `SendAssetNotFound`, and the second is the
    /// `data: None` above.
    Refused,
    /// 3741-3758 and then 3760-3807: the `TransferInfo` and the one or many
    /// `TransferPacket`s that follow it. `NumPackets == 1` sends the whole
    /// asset in one packet (3760-3770); every other count takes the chunk loop,
    /// which for `NumPackets == 0` — empty data — runs zero times and leaves
    /// the `TransferInfo` alone.
    Sent {
        info: msgs::TransferInfo,
        packets: Vec<msgs::TransferPacket>,
    },
}

/// `SendAsset` (3726-3808) over an asset the service answered with bytes.
pub fn send_asset(claim: &TransferClaim, asset: &TransferAsset) -> AssetAnswer {
    let Some(data) = asset.data.as_deref() else {
        // 3734-3738: "Cannot send asset {ID}, asset data is null".
        return AssetAnswer::Refused;
    };
    // 3755: `Transfer.TransferInfo.Size = req.AssetInf.Data.Length`, an `int`.
    // `AssetClient` caps a body at 16 MiB, so the conversion cannot fail; a
    // refusal keeps that a value rather than a cast.
    let Ok(size) = i32::try_from(data.len()) else {
        return AssetAnswer::Refused;
    };
    let mut info = msgs::TransferInfo::default();
    // 3741-3743: ChannelType 2, Status 0, TargetType 0. A refusal is not this
    // packet: `SendAssetNotFound` answers it with Status -2.
    info.transfer_info.channel_type = 2;
    info.transfer_info.status = 0;
    info.transfer_info.target_type = 0;
    info.transfer_info.size = size;
    info.transfer_info.params = claim.answer_params(asset.type_code);
    // 3756: the request's own transfer id.
    info.transfer_info.transfer_id = claim.transfer_id;

    // 3760: `NumPackets == 1` is `calculate_num_packets` answering 1, and the
    // whole asset goes in one packet. Every other count takes the loop below,
    // which for 0 runs zero times.
    let packets = if calculate_num_packets(data.len()) == 1 {
        vec![transfer_packet(claim, 0, 1, data)]
    } else {
        let mut packets = Vec::with_capacity(calculate_num_packets(data.len()));
        let mut done = 0usize;
        let mut number = 0i32;
        while done < data.len() {
            let max = MAX_TRANSFER_BYTES_PER_PACKET;
            let chunk = (data.len() - done).min(max);
            // 3793-3799: 0 while more packets follow, 1 on the last.
            let status = if data.len() - done > max { 0 } else { 1 };
            packets.push(transfer_packet(
                claim,
                number,
                status,
                &data[done..done + chunk],
            ));
            done += chunk;
            number += 1;
        }
        packets
    };
    AssetAnswer::Sent { info, packets }
}

/// `SendAssetNotFound` (3810-3821): Status -2, Size 0, the request's own
/// parameters, and no `TransferPacket` behind it.
pub fn send_asset_not_found(claim: &TransferClaim) -> msgs::TransferInfo {
    let mut info = msgs::TransferInfo::default();
    info.transfer_info.channel_type = 2;
    info.transfer_info.status = -2;
    info.transfer_info.target_type = 0;
    info.transfer_info.size = 0;
    info.transfer_info.params = claim.not_found_params();
    info.transfer_info.transfer_id = claim.transfer_id;
    info
}

/// One `TransferPacket` (3762-3769 or 3781-3802): the request's transfer id,
/// channel 2, the chunk's number, its status word and its bytes.
fn transfer_packet(
    claim: &TransferClaim,
    number: i32,
    status: i32,
    data: &[u8],
) -> msgs::TransferPacket {
    let mut packet = msgs::TransferPacket::default();
    packet.transfer_data.transfer_id = claim.transfer_id;
    packet.transfer_data.channel_type = 2;
    packet.transfer_data.packet = number;
    packet.transfer_data.status = status;
    packet.transfer_data.data = data.to_vec();
    packet
}

/// `SendTransferAbort` (3318-3325): the request's own transfer id (3321) and
/// channel type (3322), and nothing else. Nothing in the pin's asset path calls
/// it — a missing asset goes through `SendAssetNotFound` — so it exists here for
/// the row's parity and for a caller the pin has not got.
///
/// Two things a caller would owe that this function does not do, because the pin
/// does them in `SendTransferAbort` and not here: the debug line at 3323
/// ("Aborting transfer; asset request failed") and the category, which is
/// `ThrottleOutPacketType.Task` (4) at 3324 and **not** the `Asset` (6) the three
/// answers above use. The coding needs nothing: the template marks 155 `Zerocoded`
/// (3494), like 153 and 154 and unlike 17, so [`crate::AvatarPacket`]'s send path
/// takes it zero-coded on its own.
pub fn send_transfer_abort(claim: &TransferClaim) -> msgs::TransferAbort {
    let mut abort = msgs::TransferAbort::default();
    abort.transfer_info.transfer_id = claim.transfer_id;
    abort.transfer_info.channel_type = claim.channel_type;
    abort
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A claim over a fixed transfer id, for the arithmetic below. The two ids
    /// agree here, which is what `Asset` and `SimInventoryItem` both give:
    /// `MakeAssetRequest` and `AssetReceived` compute the same id for those two
    /// sources (13297-13298 against 13355, 13359).
    ///
    /// A source that parts the two ids must override **both**, because they are
    /// two fields and neither is derived: the helper leaves them together, and
    /// overriding only the one the test reads would let the other's stale value
    /// reach `answer_params`. `the_covenant_claims_diverge` does.
    fn claim(source: u8) -> TransferClaim {
        TransferClaim {
            agent: Uuid::from_u128(7),
            // The arithmetic below never reads the seat, and the two sources it
            // compares are both answered over one seat, so one generation stands
            // for every claim the helper builds.
            seat: Some(1),
            transfer_id: Uuid::from_u128(9),
            channel_type: 5,
            request_source: i32::from(source),
            source,
            request_asset: Uuid::from_u128(11),
            fetch_asset: Uuid::from_u128(11),
            params: vec![0xAB; 96],
        }
    }

    /// The estate covenant's claim: the read names the covenant (13299) while
    /// the answer's parameters name nothing, because `AssetReceived` recomputes
    /// `requestID` for `Asset` and `SimInventoryItem` alone and so leaves it at
    /// `UUID.Zero` (13321).
    #[test]
    fn the_covenant_claims_diverge() {
        let covenant = Uuid::from_u128(77);
        let claim = TransferClaim {
            fetch_asset: covenant,
            // `transfer_claim` gives every source outside `Asset` and
            // `SimInventoryItem` a nil `request_asset` (`scene_asset_transfer.rs`
            // 548-552), so the helper's 11 must be overridden too.
            request_asset: Uuid::nil(),
            request_source: SOURCE_SIM_ESTATE,
            ..claim(REQUEST_SOURCE_ASSET)
        };
        assert_eq!(claim.fetch_asset, covenant);
        assert_ne!(claim.request_asset, claim.fetch_asset);
        // 3747-3750 with a zero `RequestAssetID`.
        let params = claim.answer_params(20);
        assert_eq!(&params[..16], &[0u8; 16]);
        assert_eq!(&params[16..], &[0x14, 0x00, 0x00, 0x00]);
        // The covenant keeps `AssetRequestSource` 2, so it never takes the
        // request's own parameters (3753-3755).
        assert_eq!(claim.source, REQUEST_SOURCE_ASSET);
    }

    #[test]
    fn the_packet_count_is_the_pins() {
        // 13386-13399: 0 for empty, 1 up to the chunk size, and above it one
        // chunk plus the ceiling of the rest.
        assert_eq!(calculate_num_packets(0), 0);
        assert_eq!(calculate_num_packets(1), 1);
        assert_eq!(calculate_num_packets(600), 1);
        assert_eq!(calculate_num_packets(601), 2);
        assert_eq!(calculate_num_packets(1200), 2);
        assert_eq!(calculate_num_packets(1201), 3);
        assert_eq!(calculate_num_packets(1800), 3);
    }

    #[test]
    fn the_chunk_loop_covers_the_whole_asset_once() {
        let claim = claim(REQUEST_SOURCE_ASSET);
        let data = vec![0x41u8; 1500];
        let AssetAnswer::Sent { info, packets } = send_asset(
            &claim,
            &TransferAsset {
                type_code: 7,
                data: Some(data.clone()),
            },
        ) else {
            panic!("an asset with bytes is sent");
        };
        assert_eq!(info.transfer_info.size, 1500);
        // 1500 bytes over a 600-byte chunk: 3, and the loop's own count agrees.
        assert_eq!(packets.len(), calculate_num_packets(1500));
        let mut joined = Vec::new();
        for (index, packet) in packets.iter().enumerate() {
            assert_eq!(packet.transfer_data.packet, index as i32);
            assert!(packet.transfer_data.data.len() <= MAX_TRANSFER_BYTES_PER_PACKET);
            let last = index + 1 == packets.len();
            assert_eq!(packet.transfer_data.status, i32::from(last));
            joined.extend_from_slice(&packet.transfer_data.data);
        }
        assert_eq!(joined, data);
    }

    #[test]
    fn empty_data_answers_the_info_alone() {
        // 3760's else branch with `NumPackets == 0`: the loop at 3779 runs
        // zero times, so the viewer is told the size is 0 and gets no packet.
        let claim = claim(REQUEST_SOURCE_ASSET);
        let AssetAnswer::Sent { info, packets } = send_asset(
            &claim,
            &TransferAsset {
                type_code: 7,
                data: Some(Vec::new()),
            },
        ) else {
            panic!("an empty asset still answers");
        };
        assert_eq!(info.transfer_info.size, 0);
        assert_eq!(info.transfer_info.status, 0);
        assert!(packets.is_empty());
    }

    #[test]
    fn nil_data_is_the_pins_second_refusal() {
        // 3734-3738.
        let claim = claim(REQUEST_SOURCE_ASSET);
        assert_eq!(
            send_asset(
                &claim,
                &TransferAsset {
                    type_code: 7,
                    data: None
                }
            ),
            AssetAnswer::Refused
        );
    }

    #[test]
    fn the_twenty_parameters_carry_the_asset_id_and_its_type() {
        let claim = claim(REQUEST_SOURCE_ASSET);
        let params = claim.answer_params(10);
        assert_eq!(params.len(), 20);
        assert_eq!(&params[..16], claim.request_asset.as_bytes());
        assert_eq!(&params[16..], &[0x0A, 0x00, 0x00, 0x00]);
        // An `sbyte` above 127 sign-extends into the `int` 3749 casts.
        let params = claim.answer_params(-1);
        assert_eq!(&params[16..], &[0xFF, 0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn source_three_echoes_the_request() {
        // 3753-3755: `Params = req.Params`, the request's own bytes.
        let claim = claim(REQUEST_SOURCE_ITEM);
        assert_eq!(claim.answer_params(7), claim.params);
        assert_eq!(claim.not_found_params(), claim.params);
    }

    #[test]
    fn a_uuid_is_read_at_the_offset_or_not_at_all() {
        let mut params = vec![0u8; 96];
        params[PARAMS_REQUEST..PARAMS_REQUEST + 16].fill(0x42);
        assert_eq!(
            uuid_at(&params, PARAMS_REQUEST),
            Uuid::from_bytes([0x42; 16])
        );
        // 10225-10227's own three offsets.
        assert_eq!(uuid_at(&params, PARAMS_TASK), Uuid::nil());
        assert_eq!(uuid_at(&params, PARAMS_ITEM), Uuid::nil());
    }

    /// The constructor's boundary, measured over the package's own 1.2.9 and
    /// pinned here so a future reading cannot quietly put an `Option` back.
    #[test]
    fn a_short_array_zero_fills_rather_than_throwing() {
        let mut params = vec![0u8; 95];
        for (index, byte) in params.iter_mut().enumerate() {
            *byte = 0x10 + index as u8;
        }
        // Fifteen bytes copied, the sixteenth zero: the probe's own answer for
        // length 95 at offset 80.
        let mut expected = [0u8; 16];
        expected[..15].copy_from_slice(&params[80..95]);
        assert_eq!(uuid_at(&params, PARAMS_REQUEST), Uuid::from_bytes(expected));
        // One byte later copies fourteen and zeroes two, which is what the
        // probe answered for length 95 at offset 81.
        let mut shorter = [0u8; 16];
        shorter[..14].copy_from_slice(&params[81..95]);
        assert_eq!(
            uuid_at(&params, PARAMS_REQUEST + 1),
            Uuid::from_bytes(shorter)
        );
        // An offset past the array, and an empty array.
        assert_eq!(uuid_at(&params, 96), Uuid::nil());
        assert_eq!(uuid_at(&[], PARAMS_TASK), Uuid::nil());
        assert_eq!(uuid_at(&[], 0), Uuid::nil());
    }

    #[test]
    fn the_abort_carries_the_request_ids_and_nothing_else() {
        let abort = send_transfer_abort(&claim(REQUEST_SOURCE_ASSET));
        assert_eq!(abort.transfer_info.transfer_id, Uuid::from_u128(9));
        assert_eq!(abort.transfer_info.channel_type, 5);
    }
}
